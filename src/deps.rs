//! The runtime dependency policy.
//!
//! A package's `[dependencies]` may only name:
//!
//! - `laravel-rust` itself, with `default-features = false`;
//! - crates that `laravel-rust` already depends on (anywhere in its resolved tree), so a package
//!   adds no supply chain an application doesn't already compile;
//! - our own crates (`*-for-rust-laravel`, and their `*-for-rust-laravel-macros` companions);
//! - crates named in `also_allow`, each argued at the call site.
//!
//! `[dev-dependencies]` and `[build-dependencies]` are not checked.

use std::collections::{BTreeSet, HashMap, HashSet};
use std::path::Path;
use std::process::Command;

use serde_json::Value;

/// The suffix our own crates carry.
pub const OWN_SUFFIX: &str = "-for-rust-laravel";

/// The policy's verdict on one package.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// Direct runtime dependencies the policy rejects.
    pub disallowed: Vec<String>,
    /// Whether `laravel-rust` is a runtime dependency with its default features left on.
    pub laravel_default_features: bool,
}

/// Checks the package at `manifest_dir` and returns what the policy rejects.
///
/// # Panics
///
/// Panics when `cargo metadata` can't run or its output can't be read.
pub fn check(manifest_dir: &str, also_allow: &[&str]) -> Report {
    let metadata = metadata(manifest_dir);
    let manifest = Path::new(manifest_dir).join("Cargo.toml");
    let manifest = manifest.to_string_lossy();

    let packages = metadata["packages"].as_array().cloned().unwrap_or_default();
    let Some(package) = packages.iter().find(|package| {
        package["manifest_path"]
            .as_str()
            .is_some_and(|path| same_file(path, &manifest))
    }) else {
        panic!("`cargo metadata` doesn't list the package at {manifest}");
    };

    let allowed = allowed_names(&metadata);
    let mut report = Report::default();

    for dependency in package["dependencies"].as_array().into_iter().flatten() {
        if !dependency["kind"].is_null() {
            continue;
        }
        let name = dependency["name"].as_str().unwrap_or_default().to_owned();

        if name == "laravel-rust" {
            report.laravel_default_features = dependency["uses_default_features"].as_bool().unwrap_or(true);
            continue;
        }

        let own = name.ends_with(OWN_SUFFIX) || name.ends_with(&format!("{OWN_SUFFIX}-macros"));
        if !own && !allowed.contains(&name) && !also_allow.contains(&name.as_str()) {
            report.disallowed.push(name);
        }
    }

    report.disallowed.sort();
    report
}

/// Asserts that the package at `manifest_dir` follows the runtime dependency policy.
///
/// Pass `also_allow` for a crate the owner approved by name, with the reason in a comment.
#[track_caller]
pub fn assert_runtime_deps_allowed(manifest_dir: &str, also_allow: &[&str]) {
    let report = check(manifest_dir, also_allow);

    assert!(
        !report.laravel_default_features,
        "`laravel-rust` must be a dependency with `default-features = false`, so the package doesn't \
         force Inertia and MiniJinja on every application"
    );
    assert!(
        report.disallowed.is_empty(),
        "these runtime dependencies are neither `laravel-rust`, a crate in its dependency tree, nor one \
         of our own crates: {}. Use what laravel-rust already ships, or get the crate approved and pass \
         it in `also_allow`",
        report.disallowed.join(", ")
    );
}

/// Every crate name in `laravel-rust`'s resolved runtime tree, `laravel-rust` included.
fn allowed_names(metadata: &Value) -> HashSet<String> {
    let names: HashMap<&str, &str> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|package| Some((package["id"].as_str()?, package["name"].as_str()?)))
        .collect();

    let nodes: HashMap<&str, Vec<&str>> = metadata["resolve"]["nodes"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(|node| {
            let id = node["id"].as_str()?;
            let deps = node["deps"]
                .as_array()
                .into_iter()
                .flatten()
                .filter(|dep| {
                    dep["dep_kinds"]
                        .as_array()
                        .is_some_and(|kinds| kinds.iter().any(|kind| kind["kind"].is_null()))
                })
                .filter_map(|dep| dep["pkg"].as_str())
                .collect();
            Some((id, deps))
        })
        .collect();

    let roots: Vec<&str> = names
        .iter()
        .filter(|(_, name)| **name == "laravel-rust")
        .map(|(id, _)| *id)
        .collect();

    let mut seen: BTreeSet<&str> = BTreeSet::new();
    let mut stack = roots;
    while let Some(id) = stack.pop() {
        if seen.insert(id)
            && let Some(deps) = nodes.get(id)
        {
            stack.extend(deps.iter().copied());
        }
    }

    seen.iter()
        .filter_map(|id| names.get(id))
        .map(|name| (*name).to_owned())
        .collect()
}

fn metadata(manifest_dir: &str) -> Value {
    let cargo = std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned());
    let output = Command::new(cargo)
        .args(["metadata", "--format-version", "1", "--manifest-path"])
        .arg(Path::new(manifest_dir).join("Cargo.toml"))
        .output()
        .unwrap_or_else(|error| panic!("`cargo metadata` couldn't run: {error}"));

    assert!(
        output.status.success(),
        "`cargo metadata` failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("`cargo metadata` output isn't JSON: {error}"))
}

fn same_file(a: &str, b: &str) -> bool {
    match (Path::new(a).canonicalize(), Path::new(b).canonicalize()) {
        (Ok(a), Ok(b)) => a == b,
        _ => a == b,
    }
}
