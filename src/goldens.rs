//! Golden fixtures shared with the PHP twin.
//!
//! The PHP package is the reference. Its `tests/Fixtures/contract/*.json` files are copied
//! byte-identical into the Rust package's `tests/goldens/contract/` by
//! `./parity.sh --rust --sync <pkg>` (`./parity.sh --rust <pkg>` checks they still match), and
//! the Rust package proves it produces (and accepts) exactly the same payloads, tokens, seals and
//! ciphertexts.
//!
//! Goldens are never regenerated from Rust: a mismatch means the Rust code is wrong, or the PHP
//! fixture changed and must be copied again.

use std::path::{Path, PathBuf};

use serde_json::Value;

/// The directory goldens live in: `<manifest_dir>/tests/goldens`.
pub fn dir(manifest_dir: &str) -> PathBuf {
    Path::new(manifest_dir).join("tests").join("goldens")
}

/// Reads a golden file's bytes, relative to `tests/goldens`.
pub fn bytes(manifest_dir: &str, name: &str) -> Vec<u8> {
    let path = dir(manifest_dir).join(name);
    std::fs::read(&path).unwrap_or_else(|error| {
        panic!(
            "golden {} can't be read ({error}). Copy it from the PHP twin with `./parity.sh --rust --sync <pkg>`",
            path.display()
        )
    })
}

/// Reads a golden file as JSON, relative to `tests/goldens`.
pub fn json(manifest_dir: &str, name: &str) -> Value {
    serde_json::from_slice(&bytes(manifest_dir, name))
        .unwrap_or_else(|error| panic!("golden {name} isn't valid JSON: {error}"))
}

/// Asserts that `actual` equals the JSON golden `name` (object key order ignored).
#[track_caller]
pub fn assert_json_matches(manifest_dir: &str, name: &str, actual: &Value) {
    let expected = json(manifest_dir, name);
    if &expected != actual {
        let expected = serde_json::to_string_pretty(&expected).unwrap_or_default();
        let actual = serde_json::to_string_pretty(actual).unwrap_or_default();
        panic!("output differs from golden {name}\n--- golden\n{expected}\n--- actual\n{actual}");
    }
}

/// Asserts that `actual` equals the golden `name` byte for byte (tokens, signatures, ciphertexts).
#[track_caller]
pub fn assert_bytes_match(manifest_dir: &str, name: &str, actual: &[u8]) {
    let expected = bytes(manifest_dir, name);
    assert!(
        expected == actual,
        "output differs from golden {name}: expected {} bytes, got {} bytes\n--- golden\n{}\n--- actual\n{}",
        expected.len(),
        actual.len(),
        String::from_utf8_lossy(&expected),
        String::from_utf8_lossy(actual)
    );
}
