//! The `Cargo.toml` rules every package keeps.
//!
//! The lints stand in for the PHP twin's architecture tests: no `unsafe`, no `dbg!`, `todo!`,
//! `unimplemented!` or printing to stdout/stderr, documented public items, and the metadata
//! crates.io and our website need.

use std::path::Path;

/// Lint settings a package's `Cargo.toml` must contain, as `(table, line)`.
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

/// What a manifest is missing.
pub fn problems(manifest_dir: &str) -> Vec<String> {
    let path = Path::new(manifest_dir).join("Cargo.toml");
    let manifest =
        std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("can't read {}: {error}", path.display()));

    let mut problems = Vec::new();

    let inherits_lints = table_lines(&manifest, "lints")
        .iter()
        .any(|line| normalise(line) == "workspace=true");

    for (table, line) in REQUIRED_LINTS {
        let table = if inherits_lints {
            format!("workspace.{table}")
        } else {
            (*table).to_owned()
        };
        if !table_lines(&manifest, &table)
            .iter()
            .any(|candidate| normalise(candidate) == normalise(line))
        {
            problems.push(format!("[{table}] is missing `{line}`"));
        }
    }

    let package = table_lines(&manifest, "package");
    for key in REQUIRED_PACKAGE_KEYS {
        if !package.iter().any(|line| {
            line.split('=').next().is_some_and(|name| {
                let name = name.trim();
                name == *key || name == format!("{key}.workspace")
            })
        }) {
            problems.push(format!("[package] is missing `{key}`"));
        }
    }

    if let Some(name) = package.iter().find_map(|line| value_of(line, "name"))
        && let Some(homepage) = package.iter().find_map(|line| value_of(line, "homepage"))
    {
        let expected = format!("https://roundly-consulting.com/open-source/docs/{name}");
        if homepage != expected {
            problems.push(format!("[package] homepage should be `{expected}`"));
        }
    }

    problems
}

/// Asserts that the manifest keeps the required lints and package metadata.
#[track_caller]
pub fn assert_manifest_conforms(manifest_dir: &str) {
    let problems = problems(manifest_dir);
    assert!(
        problems.is_empty(),
        "Cargo.toml doesn't follow the package rules:\n- {}",
        problems.join("\n- ")
    );
}

fn table_lines<'a>(manifest: &'a str, table: &str) -> Vec<&'a str> {
    let header = format!("[{table}]");
    manifest
        .lines()
        .skip_while(|line| line.trim() != header)
        .skip(1)
        .take_while(|line| !line.trim_start().starts_with('['))
        .map(str::trim)
        .filter(|line| !line.is_empty() && !line.starts_with('#'))
        .collect()
}

fn value_of(line: &str, key: &str) -> Option<String> {
    let (name, value) = line.split_once('=')?;
    (name.trim() == key).then(|| value.trim().trim_matches('"').to_owned())
}

fn normalise(line: &str) -> String {
    line.chars().filter(|c| !c.is_whitespace()).collect()
}
