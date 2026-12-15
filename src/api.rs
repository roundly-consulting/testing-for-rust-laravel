//! The public API reaches every action.
//!
//! A package's behaviour lives in actions (`src/actions/**`, one struct with `execute()` each).
//! Its manager (`src/manager.rs` or `src/manager/**`) is the one door host code uses, so every
//! public action must be reachable through it. An action only the package itself uses is
//! `pub(crate)` and isn't checked.
//!
//! Both are read as Rust tokens. An action is a `pub struct` in an action file, outside
//! `#[cfg(test)]` items (a comment, a string or a `pub(crate) struct` is none). It counts as
//! reached when its name is code in the manager: a comment, a doc line, a string or a `use`
//! line naming it doesn't count, but a name it is imported `as` does.

use std::collections::BTreeSet;
use std::path::{Path, PathBuf};

use proc_macro2::{Delimiter, TokenStream, TokenTree};

/// Public action struct names under `src/actions`, sorted.
///
/// # Panics
///
/// Panics when an action file isn't valid Rust tokens.
pub fn actions(manifest_dir: &str) -> Vec<String> {
    let mut names = Vec::new();
    for path in rust_files(&Path::new(manifest_dir).join("src").join("actions")) {
        let Ok(source) = std::fs::read_to_string(&path) else {
            continue;
        };
        let tokens: TokenStream = source
            .parse()
            .unwrap_or_else(|error| panic!("{} isn't valid Rust: {error}", path.display()));
        collect_public_structs(tokens, &mut names);
    }
    names.sort();
    names.dedup();
    names
}

/// `pub struct Name` items in `tokens`, also inside inline modules, but not in (or as) an item
/// under `#[cfg(test)]`.
fn collect_public_structs(tokens: TokenStream, names: &mut Vec<String>) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    let mut skip_item = false;
    let mut index = 0;
    while let Some(token) = tokens.get(index) {
        index += 1;
        match token {
            // An attribute: `#[..]` or `#![..]`.
            TokenTree::Punct(punct) if punct.as_char() == '#' => {
                if matches!(tokens.get(index), Some(TokenTree::Punct(bang)) if bang.as_char() == '!') {
                    index += 1;
                }
                if let Some(TokenTree::Group(attribute)) = tokens.get(index) {
                    index += 1;
                    skip_item |= is_cfg_test(attribute.stream());
                }
            }
            // The item ends at its `;` or its body.
            TokenTree::Punct(punct) if punct.as_char() == ';' => skip_item = false,
            TokenTree::Group(group) if group.delimiter() == Delimiter::Brace => {
                let is_module =
                    matches!(tokens.get(index.saturating_sub(3)), Some(TokenTree::Ident(ident)) if ident == "mod");
                if is_module && !skip_item {
                    collect_public_structs(group.stream(), names);
                }
                skip_item = false;
            }
            TokenTree::Ident(ident) if ident == "pub" && !skip_item => {
                if let (Some(TokenTree::Ident(keyword)), Some(TokenTree::Ident(name))) =
                    (tokens.get(index), tokens.get(index + 1))
                    && keyword == "struct"
                {
                    names.push(name.to_string());
                }
            }
            _ => {}
        }
    }
}

/// Whether an attribute's tokens are `cfg(..)` naming `test` (`cfg(test)`, `cfg(all(test, ..))`).
fn is_cfg_test(attribute: TokenStream) -> bool {
    fn names_test(tokens: TokenStream) -> bool {
        tokens.into_iter().any(|token| match token {
            TokenTree::Ident(ident) => ident == "test",
            TokenTree::Group(group) => names_test(group.stream()),
            _ => false,
        })
    }
    let mut tokens = attribute.into_iter();
    matches!(tokens.next(), Some(TokenTree::Ident(ident)) if ident == "cfg")
        && matches!(tokens.next(), Some(TokenTree::Group(group)) if names_test(group.stream()))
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
    let mut aliases = Vec::new();
    for path in &manager_files {
        let Ok(source) = std::fs::read_to_string(path) else {
            continue;
        };
        let tokens: TokenStream = source
            .parse()
            .unwrap_or_else(|error| panic!("{} isn't valid Rust: {error}", path.display()));
        collect_identifiers(tokens, &mut named, &mut aliases);
    }
    // `use crate::actions::CreateComment as Create;` + `Create::new()` reaches `CreateComment`.
    for (original, alias) in aliases {
        if named.contains(&alias) {
            named.insert(original);
        }
    }

    actions(manifest_dir)
        .into_iter()
        .filter(|name| !named.contains(name))
        .collect()
}

/// Every identifier in `tokens` outside `use` items, and the `X as Y` pairs of those items.
/// Comments are gone once the source is tokens, and doc comments and strings are literals, so
/// neither names an action.
fn collect_identifiers(tokens: TokenStream, named: &mut BTreeSet<String>, aliases: &mut Vec<(String, String)>) {
    let mut tokens = tokens.into_iter().peekable();
    while let Some(token) = tokens.next() {
        match token {
            // `use path::to::Item;`, but not the precise-capturing `use<'a>` in a signature.
            TokenTree::Ident(ident)
                if ident == "use"
                    && !matches!(tokens.peek(), Some(TokenTree::Punct(punct)) if punct.as_char() == '<') =>
            {
                let mut item = Vec::new();
                for token in tokens.by_ref() {
                    if matches!(&token, TokenTree::Punct(punct) if punct.as_char() == ';') {
                        break;
                    }
                    item.push(token);
                }
                collect_aliases(item, aliases);
            }
            TokenTree::Ident(ident) => {
                named.insert(ident.to_string());
            }
            TokenTree::Group(group) => collect_identifiers(group.stream(), named, aliases),
            TokenTree::Punct(_) | TokenTree::Literal(_) => {}
        }
    }
}

/// The `X as Y` pairs of a `use` item's tokens, also inside `{..}` groups.
fn collect_aliases(tokens: impl IntoIterator<Item = TokenTree>, aliases: &mut Vec<(String, String)>) {
    let tokens: Vec<TokenTree> = tokens.into_iter().collect();
    for (index, token) in tokens.iter().enumerate() {
        match token {
            TokenTree::Ident(keyword) if keyword == "as" => {
                if let (Some(TokenTree::Ident(original)), Some(TokenTree::Ident(alias))) = (
                    index.checked_sub(1).and_then(|before| tokens.get(before)),
                    tokens.get(index + 1),
                ) {
                    aliases.push((original.to_string(), alias.to_string()));
                }
            }
            TokenTree::Group(group) => collect_aliases(group.stream(), aliases),
            _ => {}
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
