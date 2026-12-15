//! The `Cargo.toml` rules every package keeps.
//!
//! The lints stand in for the PHP twin's architecture tests: no `unsafe`, no `dbg!`, `todo!`,
//! `unimplemented!` or printing to stdout/stderr, documented public items, and the metadata
//! crates.io and our website need.
//!
//! The manifest is parsed as TOML, so a trailing comment or the table form of a lint
//! (`dbg_macro = { level = "deny", priority = 1 }`) is read like the short form. A member that
//! inherits its lints or package keys (`[lints] workspace = true`, `version.workspace = true`)
//! is checked against its workspace root's `[workspace.lints]` and `[workspace.package]`.
//! Checking a workspace root checks every member too, as `cargo metadata` lists them (globs,
//! `exclude` and path dependencies inside the workspace included).
//!
//! A lint may be stricter than required: `missing_docs = "deny"` meets `missing_docs = "warn"`
//! (`allow` < `warn` < `deny` < `forbid`).

use std::cell::OnceCell;
use std::path::{Path, PathBuf};
use std::process::Command;

use toml::{Table, Value};

/// Lint settings a package's `Cargo.toml` must contain, as `(table, lint = "level")`.
pub const REQUIRED_LINTS: &[(&str, &str)] = &[
    ("lints.rust", "unsafe_code = \"forbid\""),
    ("lints.rust", "missing_docs = \"warn\""),
    ("lints.clippy", "dbg_macro = \"deny\""),
    ("lints.clippy", "todo = \"deny\""),
    ("lints.clippy", "unimplemented = \"deny\""),
    ("lints.clippy", "print_stdout = \"deny\""),
    ("lints.clippy", "print_stderr = \"deny\""),
];

/// `[package]` keys a published crate needs.
pub const REQUIRED_PACKAGE_KEYS: &[&str] = &[
    "name",
    "version",
    "edition",
    "rust-version",
    "description",
    "license",
    "repository",
    "homepage",
    "documentation",
    "readme",
    "keywords",
    "categories",
];

/// What the manifest at `manifest_dir` is missing. For a workspace root, each member's problems
/// follow, prefixed with the member's folder (`macros: [package] is missing ...`).
///
/// # Panics
///
/// Panics when a manifest can't be read or isn't valid TOML, or (for a workspace root) when
/// `cargo metadata` can't list the members.
pub fn problems(manifest_dir: &str) -> Vec<String> {
    let dir = Path::new(manifest_dir);
    let manifest = read(dir);
    let mut problems = package_problems(dir, &manifest);

    if manifest.contains_key("workspace") {
        for member_dir in workspace_members(dir) {
            if same_dir(&member_dir, dir) {
                continue;
            }
            let label = member_dir
                .strip_prefix(canonical(dir))
                .map_or_else(|_| member_dir.display().to_string(), |path| path.display().to_string());
            let member_manifest = read(&member_dir);
            problems.extend(
                package_problems(&member_dir, &member_manifest)
                    .into_iter()
                    .map(|problem| format!("{label}: {problem}")),
            );
        }
    }

    problems
}

/// Asserts that the manifest (and every workspace member's) keeps the required lints and
/// package metadata.
#[track_caller]
pub fn assert_manifest_conforms(manifest_dir: &str) {
    let problems = problems(manifest_dir);
    assert!(
        problems.is_empty(),
        "Cargo.toml doesn't follow the package rules:\n- {}",
        problems.join("\n- ")
    );
}

/// The problems of one package manifest (a virtual workspace manifest has none).
fn package_problems(dir: &Path, manifest: &Table) -> Vec<String> {
    let Some(package) = manifest.get("package").and_then(Value::as_table) else {
        return Vec::new();
    };

    let root = OnceCell::new();
    let workspace = || root.get_or_init(|| workspace_root(dir));
    let mut problems = Vec::new();

    let inherits_lints = manifest
        .get("lints")
        .and_then(|lints| lints.get("workspace"))
        .and_then(Value::as_bool)
        .unwrap_or(false);
    let lints_root = if inherits_lints { workspace() } else { manifest };

    for (table, line) in REQUIRED_LINTS {
        let path = if inherits_lints {
            format!("workspace.{table}")
        } else {
            (*table).to_owned()
        };
        let (lint, level) = line.split_once(" = ").unwrap_or((line, ""));
        let level = level.trim_matches('"');
        let found = lookup(lints_root, &format!("{path}.{lint}"));
        if lint_level(found).and_then(strictness) < strictness(level) {
            problems.push(format!("[{path}] is missing `{line}`"));
        }
    }

    for key in REQUIRED_PACKAGE_KEYS {
        if package_value(package, key, &workspace).is_none() {
            problems.push(format!("[package] is missing `{key}`"));
        }
    }

    if let Some(name) = package.get("name").and_then(Value::as_str)
        && let Some(homepage) = package_value(package, "homepage", &workspace)
    {
        // A `-macros` companion is documented on its main crate's page.
        let crate_name = name.strip_suffix("-macros").unwrap_or(name);
        let expected = format!("https://roundly-consulting.com/open-source/docs/{crate_name}");
        if homepage.as_str() != Some(expected.as_str()) {
            problems.push(format!("[package] homepage should be `{expected}`"));
        }
    }

    problems
}

/// A `[package]` key's value, following `key.workspace = true` to `[workspace.package]`.
fn package_value<'a>(package: &'a Table, key: &str, workspace: &impl Fn() -> &'a Table) -> Option<&'a Value> {
    let value = package.get(key)?;
    let inherited = value.get("workspace").and_then(Value::as_bool).unwrap_or(false);
    if inherited {
        lookup(workspace(), &format!("workspace.package.{key}"))
    } else {
        Some(value)
    }
}

/// A lint's level: `"deny"` or `{ level = "deny", priority = .. }`.
fn lint_level(value: Option<&Value>) -> Option<&str> {
    match value? {
        Value::String(level) => Some(level),
        Value::Table(table) => table.get("level").and_then(Value::as_str),
        _ => None,
    }
}

/// How strict a lint level is: `allow` < `warn` < `deny` < `forbid`.
fn strictness(level: &str) -> Option<u8> {
    ["allow", "warn", "deny", "forbid"]
        .iter()
        .position(|known| *known == level)
        .and_then(|position| u8::try_from(position).ok())
}

fn lookup<'a>(table: &'a Table, dotted: &str) -> Option<&'a Value> {
    let mut parts = dotted.split('.');
    let mut value = table.get(parts.next()?)?;
    for part in parts {
        value = value.get(part)?;
    }
    Some(value)
}

/// The manifest of the workspace `dir` belongs to: the nearest one up (`dir` included) with a
/// `[workspace]` table, or an empty table when there's none.
fn workspace_root(dir: &Path) -> Table {
    dir.ancestors()
        .filter(|ancestor| ancestor.join("Cargo.toml").is_file())
        .map(read)
        .find(|manifest| manifest.contains_key("workspace"))
        .unwrap_or_default()
}

/// The folders of every workspace member, sorted, as `cargo metadata` resolves them.
fn workspace_members(dir: &Path) -> Vec<PathBuf> {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--no-deps", "--manifest-path"])
        .arg(dir.join("Cargo.toml"))
        .output()
        .unwrap_or_else(|error| panic!("`cargo metadata` couldn't run: {error}"));
    assert!(
        output.status.success(),
        "`cargo metadata` failed in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );
    let metadata: serde_json::Value = serde_json::from_slice(&output.stdout)
        .unwrap_or_else(|error| panic!("`cargo metadata` output isn't JSON: {error}"));

    let ids: Vec<&str> = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(serde_json::Value::as_str)
        .collect();
    let mut dirs: Vec<PathBuf> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|package| package["id"].as_str().is_some_and(|id| ids.contains(&id)))
        .filter_map(|package| package["manifest_path"].as_str())
        .filter_map(|manifest| Path::new(manifest).parent().map(canonical))
        .collect();
    dirs.sort();
    dirs
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn read(dir: &Path) -> Table {
    let path = dir.join("Cargo.toml");
    let text = std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("can't read {}: {error}", path.display()));
    text.parse()
        .unwrap_or_else(|error| panic!("{} isn't valid TOML: {error}", path.display()))
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (a.canonicalize(), b.canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
