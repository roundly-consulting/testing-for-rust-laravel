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

/// Lower-case modules ending in a capitalised type name, optionally with a leading `::`. Where
/// it may start is decided in [`rust_paths`], because the regex crate has no look-behind.
static RUST_PATH: LazyLock<Regex> =
    LazyLock::new(|| Regex::new(r"(?:::)?(?:[a-z_][a-z0-9_]*::)+[A-Z][A-Za-z0-9_]*").expect("valid regex"));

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
    rust_paths(text).into_iter().chain(
        PHP_CLASS
            .captures_iter(text)
            .filter_map(|captures| captures.get(1))
            .map(|name| name.as_str()),
    )
}

/// The Rust paths in `text`. A match glued to an identifier (`xapp::User`) or continuing a longer
/// path (`Foo::bar::Baz`, after `Foo::`) is not one; one after a single `:` (`type:app::User`), or
/// starting with `::` (`::app::User`), is.
fn rust_paths(text: &str) -> Vec<&str> {
    let is_ident = |byte: u8| byte.is_ascii_alphanumeric() || byte == b'_';
    let bytes = text.as_bytes();
    let mut found = Vec::new();
    let mut from = 0;
    while let Some(path) = RUST_PATH.find_at(text, from) {
        let before = &bytes[..path.start()];
        let glued = match before {
            [.., previous] if is_ident(*previous) => true,
            [.., b':', b':'] => {
                path.as_str().starts_with("::") || before.len() < 3 || is_ident(before[before.len() - 3])
            }
            _ => false,
        };
        if glued {
            // Try again one byte in: the path may still start later in this match.
            from = path.start() + text[path.start()..].chars().next().map_or(1, char::len_utf8);
        } else {
            found.push(path.as_str());
            from = path.end();
        }
    }
    found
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
