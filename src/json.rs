//! No class or type names over the wire.
//!
//! A response, broadcast or notification payload refers to a host model as
//! `{"id": .., "type": "<morph name>"}`. It never carries a Rust type path
//! (`app::models::User`, `crate::…`, `std::…`) or a PHP class name (`App\Models\User`).

use regex::Regex;
use serde_json::Value;

/// Every string in `value` that looks like a type path, as `(json pointer, string)`.
pub fn leaks(value: &Value) -> Vec<(String, String)> {
    let rust = Regex::new(r"^[A-Za-z_][A-Za-z0-9_]*(::[A-Za-z_][A-Za-z0-9_]*)+(<.*>)?$").expect("valid regex");
    let php = Regex::new(r"^\\?[A-Z][A-Za-z0-9_]*(\\[A-Z][A-Za-z0-9_]*)+$").expect("valid regex");

    let mut found = Vec::new();
    walk(value, "", &mut |pointer, text| {
        if rust.is_match(text) || php.is_match(text) {
            found.push((pointer.to_owned(), text.to_owned()));
        }
    });
    found
}

/// Asserts that no string in `value` is a Rust type path or a PHP class name.
#[track_caller]
pub fn assert_no_class_names(value: &Value) {
    let leaks = leaks(value);
    assert!(
        leaks.is_empty(),
        "the payload carries type names: {}. Render host models as {{id, type: <morph name>}}",
        leaks
            .iter()
            .map(|(pointer, text)| format!("{pointer} = {text:?}"))
            .collect::<Vec<_>>()
            .join(", ")
    );
}

fn walk(value: &Value, pointer: &str, visit: &mut impl FnMut(&str, &str)) {
    match value {
        Value::String(text) => visit(pointer, text),
        Value::Array(items) => {
            for (index, item) in items.iter().enumerate() {
                walk(item, &format!("{pointer}/{index}"), visit);
            }
        }
        Value::Object(map) => {
            for (key, item) in map {
                walk(
                    item,
                    &format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1")),
                    visit,
                );
            }
        }
        _ => {}
    }
}
