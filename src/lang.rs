//! Translation parity between locales.
//!
//! Packages that ship language files ship `en` and `sk` with the same keys and the same
//! placeholders in every line. The files are `resources/lang/<locale>/<group>.json`, the shape the
//! package toolkit's translator reads and `parity.sh` exports from the PHP twin.

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::Value;

/// Every line of every group of `locale`, as `group.path.to.line` → line.
pub fn lines(lang_dir: &Path, locale: &str) -> BTreeMap<String, String> {
    let dir = lang_dir.join(locale);
    let entries = std::fs::read_dir(&dir).unwrap_or_else(|error| panic!("can't read {}: {error}", dir.display()));

    let mut lines = BTreeMap::new();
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
        flatten(&group, &value, &mut lines);
    }
    lines
}

/// The `:placeholders` a line uses, lower-cased.
pub fn placeholders(line: &str) -> BTreeSet<String> {
    let mut found = BTreeSet::new();
    let mut rest = line;
    while let Some(index) = rest.find(':') {
        let after = &rest[index + 1..];
        let name: String = after
            .chars()
            .take_while(|c| c.is_ascii_alphanumeric() || *c == '_')
            .collect();
        if name.chars().next().is_some_and(|c| c.is_ascii_alphabetic()) {
            found.insert(name.to_ascii_lowercase());
        }
        rest = &after[name.len()..];
    }
    found
}

/// What differs between the locales under `lang_dir` (the first locale is the reference).
pub fn problems(lang_dir: &Path, locales: &[&str]) -> Vec<String> {
    let Some((reference, others)) = locales.split_first() else {
        return Vec::new();
    };
    let base = lines(lang_dir, reference);
    let mut problems = Vec::new();

    if base.is_empty() {
        problems.push(format!("`{reference}` has no lines"));
    }

    for locale in others {
        let other = lines(lang_dir, locale);
        for key in base.keys().filter(|key| !other.contains_key(*key)) {
            problems.push(format!("`{locale}` is missing `{key}`"));
        }
        for key in other.keys().filter(|key| !base.contains_key(*key)) {
            problems.push(format!("`{locale}` has `{key}`, which `{reference}` doesn't"));
        }
        for (key, line) in &base {
            if let Some(translated) = other.get(key)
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

fn flatten(prefix: &str, value: &Value, lines: &mut BTreeMap<String, String>) {
    match value {
        Value::Object(map) => {
            for (key, value) in map {
                flatten(&format!("{prefix}.{key}"), value, lines);
            }
        }
        Value::String(line) => {
            lines.insert(prefix.to_owned(), line.clone());
        }
        other => {
            lines.insert(prefix.to_owned(), other.to_string());
        }
    }
}
