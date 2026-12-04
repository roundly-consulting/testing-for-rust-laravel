//! The public API reaches every action.
//!
//! A package's behaviour lives in actions (`src/actions/**`, one struct with `execute()` each).
//! Its manager (`src/manager.rs` or `src/manager/**`) is the one door host code uses, so every
//! public action must be reachable through it. An action only the package itself uses is
//! `pub(crate)` and isn't checked.
//!
//! The manager's source is read as Rust tokens: an action counts as reached when its name is
//! code. A comment, a doc line, a string or a `use` line naming it doesn't count.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use proc_macro2::{TokenStream, TokenTree};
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

/// Public actions the manager's code never names (comments, strings and `use` lines aside).
///
/// # Panics
///
/// Panics when the manager's source isn't valid Rust tokens.
pub fn unreached(manifest_dir: &str) -> Vec<String> {
    let src = Path::new(manifest_dir).join("src");
    let mut manager_files = rust_files(&src.join("manager"));
    let single = src.join("manager.rs");
    if single.is_file() {
        manager_files.push(single);
    }

    let mut named = BTreeSet::new();
    for path in &manager_files {
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        let tokens: TokenStream = source
            .parse()
            .unwrap_or_else(|error| panic!("{} isn't valid Rust: {error}", path.display()));
        collect_identifiers(tokens, &mut named);
    }

    actions(manifest_dir)
        .into_iter()
        .filter(|name| !named.contains(name))
        .collect()
}

/// Every identifier in `tokens` outside `use` items. Comments are gone once the source is
/// tokens, and doc comments and strings are literals, so neither names an action.
fn collect_identifiers(tokens: TokenStream, named: &mut BTreeSet<String>) {
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token {
            // `use path::to::Item;`, but not the precise-capturing `use<'a>` in a signature.
            TokenTree::Ident(ident)
                if ident == "use"
                    && !matches!(tokens.peek(), Some(TokenTree::Punct(punct)) if punct.as_char() == '<') =>
            {
                for token in tokens.by_ref() {
                    if matches!(&token, TokenTree::Punct(punct) if punct.as_char() == ';') {
                        break;
                    }
                }
            }
            TokenTree::Ident(ident) => {
                named.insert(ident.to_string());
            }
            TokenTree::Group(group) => collect_identifiers(group.stream(), named),
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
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
