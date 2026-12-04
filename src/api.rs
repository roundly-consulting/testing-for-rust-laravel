//! The public API reaches every action.
//!
//! A package's behaviour lives in actions (`src/actions/**`, one struct with `execute()` each).
//! Its manager (`src/manager.rs` or `src/manager/**`) is the one door host code uses, so every
//! public action must be reachable through it. An action only the package itself uses is
//! `pub(crate)` and isn't checked.

use std::path::{Path, PathBuf};

use regex::Regex;

/// Public action struct names under `src/actions`, sorted.
pub fn actions(manifest_dir: &str) -> Vec<String> {
    let pattern = Regex::new(r"(?m)^\s*pub\s+struct\s+([A-Z][A-Za-z0-9_]*)").expect("valid regex");
    let mut names: Vec<String> = rust_files(&Path::new(manifest_dir).join("src").join("actions"))
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .flat_map(|source| {
            pattern
                .captures_iter(&source)
                .map(|captures| captures[1].to_owned())
                .collect::<Vec<_>>()
        })
        .collect();
    names.sort();
    names.dedup();
    names
}

/// Public actions the manager source never names.
pub fn unreached(manifest_dir: &str) -> Vec<String> {
    let src = Path::new(manifest_dir).join("src");
    let mut manager_files = rust_files(&src.join("manager"));
    let single = src.join("manager.rs");
    if single.is_file() {
        manager_files.push(single);
    }

    let manager: String = manager_files
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .collect::<Vec<_>>()
        .join("\n");

    actions(manifest_dir)
        .into_iter()
        .filter(|name| {
            let word = Regex::new(&format!(r"\b{name}\b")).expect("valid regex");
            !word.is_match(&manager)
        })
        .collect()
}

/// Asserts that the manager names every public action. `expected_actions` pins how many there
/// are, so the check can't pass over an empty or misplaced `src/actions` directory.
#[track_caller]
pub fn assert_manager_reaches_every_action(manifest_dir: &str, expected_actions: usize) {
    let found = actions(manifest_dir);
    assert_eq!(
        found.len(),
        expected_actions,
        "expected {expected_actions} public actions in src/actions, found {}: {}",
        found.len(),
        found.join(", ")
    );

    let unreached = unreached(manifest_dir);
    assert!(
        unreached.is_empty(),
        "the manager doesn't reach these public actions: {}. Add a manager method, or make the action \
         `pub(crate)` if only the package uses it",
        unreached.join(", ")
    );
}

fn rust_files(dir: &PathBuf) -> Vec<PathBuf> {
    let mut files = Vec::new();
    let Ok(entries) = std::fs::read_dir(dir) else {
        return files;
    };
    for entry in entries.flatten() {
        let path = entry.path();
        if path.is_dir() {
            files.extend(rust_files(&path));
        } else if path.extension().and_then(|ext| ext.to_str()) == Some("rs") {
            files.push(path);
        }
    }
    files.sort();
    files
}
