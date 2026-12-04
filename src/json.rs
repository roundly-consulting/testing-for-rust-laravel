//! No class or type names over the wire.
//!
//! A response, broadcast or notification payload refers to a host model as
//! `{"id": .., "type": "<morph name>"}`. It never carries a Rust type path
//! (`app::models::User`, `crate::Post`, `std::…`) or a PHP class name (`App\Models\User`).
//!
//! Every object key and every string value is searched, at any depth, the way the PHP twin's
//! `toExposeNoClassNames()` does:
//!
//! - a Rust path anywhere in the text: lower-case modules joined by `::`, ending in a
//!   capitalised type name. That catches `type_name::<&User>()` (`&app::models::User`),
//!   `Option<…>`, `dyn …`, tuples, slices and a name inside prose, but not a translation key
//!   such as `comments::messages.posted`, whose last segment is lower-case;
//! - a PHP class name with capitalised segments anywhere in the text (`App\Models\User`,
//!   `\App\Models\User`), also when it was JSON-encoded into a string (`App\\Models\\User`).
//!
//! A payload with nothing in it (`{}`, `[]`, only empty containers) fails: "it carries no type
//! names" would pass without anything having rendered.

use std::sync::LazyLock;

use regex::Regex;
use serde_json::Value;

/// Lower-case modules ending in a capitalised type name, not preceded by an identifier or `:`.
static RUST_PATH: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^A-Za-z0-9_:])((?:[a-z_][a-z0-9_]*::)+[A-Z][A-Za-z0-9_]*)").expect("valid regex")
});

/// The PHP twin's class name: capitalised segments joined by one or more backslashes, not
/// preceded by an identifier or a backslash.
static PHP_CLASS: LazyLock<Regex> = LazyLock::new(|| {
    Regex::new(r"(?:^|[^A-Za-z0-9_\\])(\\*[A-Z][A-Za-z0-9_]*(?:\\+[A-Z][A-Za-z0-9_]*)+)").expect("valid regex")
});

/// Every key and string in `value` that holds a type path, as `(json pointer, text)`. For a key,
/// the pointer names the key itself.
pub fn leaks(value: &Value) -> Vec<(String, String)> {
    let mut found = Vec::new();
    walk(value, "", &mut |pointer, text| {
        if names(text).next().is_some() {
            found.push((pointer.to_owned(), text.to_owned()));
        }
    });
    found
}

/// Asserts that `value` holds something, and that no key or string in it carries a Rust type
/// path or a PHP class name.
#[track_caller]
pub fn assert_no_class_names(value: &Value) {
    assert!(
        values(value) > 0,
        "there is nothing to check: the payload is empty, so \"it carries no type names\" would pass \
         without anything having rendered. Assert on the populated payload"
    );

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

/// The type names inside `text`.
fn names(text: &str) -> impl Iterator<Item = &str> {
    RUST_PATH
        .captures_iter(text)
        .chain(PHP_CLASS.captures_iter(text))
        .filter_map(|captures| captures.get(1))
        .map(|name| name.as_str())
}

/// How many values (not containers) `value` holds. A bare top-level `null` is none, a `null`
/// inside a container is one.
fn values(value: &Value) -> usize {
    match value {
        Value::Null => 0,
        Value::Array(items) => items.iter().map(inner_values).sum(),
        Value::Object(map) => map.values().map(inner_values).sum(),
        _ => 1,
    }
}

fn inner_values(value: &Value) -> usize {
    match value {
        Value::Array(_) | Value::Object(_) => values(value),
        _ => 1,
    }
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
                let pointer = format!("{pointer}/{}", key.replace('~', "~0").replace('/', "~1"));
                visit(&pointer, key);
                walk(item, &pointer, visit);
            }
        }
        _ => {}
    }
}
