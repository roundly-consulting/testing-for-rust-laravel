//! Translation parity between locales.
//!
//! Packages that ship language files ship `en` and `sk` with the same keys and the same
//! placeholders in every line. The files are `resources/lang/<locale>/<group>.json`, the shape the
//! package toolkit's translator reads and `parity.sh` exports from the PHP twin.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;
use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

static PLACEHOLDER: LazyLock<Regex> = LazyLock::new(|| Regex::new(r":([A-Za-z_][A-Za-z0-9_]*)").expect("valid regex"));

/// Every line of every group of `locale`, as `group.path.to.line` → line. A value that isn't a
/// string is given as its JSON text; [`problems`] reports it.
pub fn lines(lang_dir: &Path, locale: &str) -> BTreeMap<String, String> {
    leaves(lang_dir, locale)
        .into_iter()
        .map(|(key, value)| match value {
            Value::String(line) => (key, line),
            other => (key, other.to_string()),
        })
        .collect()
}

/// Every leaf of every group of `locale`: a string, or any other JSON value where a line belongs.
fn leaves(lang_dir: &Path, locale: &str) -> BTreeMap<String, Value> {
    let dir = lang_dir.join(locale);
    let entries = std::fs::read_dir(&dir).unwrap_or_else(|error| panic!("can't read {}: {error}", dir.display()));

    let mut leaves = BTreeMap::new();
    for entry in entries.flatten() {
        let path = entry.path();
        if path.extension().and_then(|ext| ext.to_str()) != Some("json") {
            continue;
        }
        let group = path
            .file_stem()
            .and_then(|stem| stem.to_str())
            .unwrap_or_default()
            .to_owned();
        let text =
            std::fs::read_to_string(&path).unwrap_or_else(|error| panic!("can't read {}: {error}", path.display()));
        let value: Value =
            serde_json::from_str(&text).unwrap_or_else(|error| panic!("{} isn't valid JSON: {error}", path.display()));
        flatten(&group, value, &mut leaves);
    }
    leaves
}

/// The `:placeholders` a line uses, with the PHP twin's `TranslationsTest` rule
/// `/:([A-Za-z_][A-Za-z0-9_]*)/`: case-sensitive (`:name` and `:NAME` render differently), and a
/// name may start with `_`.
pub fn placeholders(line: &str) -> BTreeSet<String> {
    PLACEHOLDER
        .captures_iter(line)
        .map(|captures| captures[1].to_owned())
        .collect()
}

/// What differs between the locales under `lang_dir` (the first locale is the reference), and
/// every line that isn't a non-empty string: the translator reads only strings, so a `null`,
/// number or list silently falls back to another locale.
pub fn problems(lang_dir: &Path, locales: &[&str]) -> Vec<String> {
    let Some((reference, others)) = locales.split_first() else {
        return Vec::new();
    };
    let base = leaves(lang_dir, reference);
    let mut problems = Vec::new();

    if base.is_empty() {
        problems.push(format!("`{reference}` has no lines"));
    }
    problems.extend(not_lines(reference, &base));

    for locale in others {
        let other = leaves(lang_dir, locale);
        problems.extend(not_lines(locale, &other));
        for key in base.keys().filter(|key| !other.contains_key(*key)) {
            problems.push(format!("`{locale}` is missing `{key}`"));
        }
        for key in other.keys().filter(|key| !base.contains_key(*key)) {
            problems.push(format!("`{locale}` has `{key}`, which `{reference}` doesn't"));
        }
        for (key, line) in &base {
            if let (Value::String(line), Some(Value::String(translated))) = (line, other.get(key))
                && placeholders(line) != placeholders(translated)
            {
                problems.push(format!(
                    "`{locale}` `{key}` uses different placeholders than `{reference}`"
                ));
            }
        }
    }

    problems
}

/// The leaves of `locale` that aren't a non-empty string.
fn not_lines(locale: &str, leaves: &BTreeMap<String, Value>) -> Vec<String> {
    leaves
        .iter()
        .filter_map(|(key, value)| match value {
            Value::String(line) if line.is_empty() => Some(format!("`{locale}` `{key}` is empty")),
            Value::String(_) => None,
            _ => Some(format!("`{locale}` `{key}` is not a string")),
        })
        .collect()
}

/// Asserts that every locale under `<manifest_dir>/resources/lang` holds the same keys and
/// placeholders as the first one.
#[track_caller]
pub fn assert_locales_match(manifest_dir: &str, locales: &[&str]) {
    let dir = Path::new(manifest_dir).join("resources").join("lang");
    let problems = problems(&dir, locales);
    assert!(
        problems.is_empty(),
        "the language files differ:\n- {}",
        problems.join("\n- ")
    );
}

fn flatten(prefix: &str, value: Value, leaves: &mut BTreeMap<String, Value>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                flatten(&format!("{prefix}.{key}"), value, leaves);
            }
        }
        other => {
            leaves.insert(prefix.to_owned(), other);
        }
    }
}
