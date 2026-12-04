//! Tests for the assertions.

use std::path::Path;

use serde_json::json;
use testing_for_rust_laravel::{api, deps, goldens, json, lang, manifest};

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn fixture(name: &str) -> String {
    Path::new(DIR)
        .join("tests/fixtures")
        .join(name)
        .to_string_lossy()
        .into_owned()
}

#[test]
fn this_crate_follows_the_dependency_policy() {
    deps::assert_runtime_deps_allowed(DIR, &[]);
}

#[test]
fn this_crate_keeps_the_manifest_rules() {
    manifest::assert_manifest_conforms(DIR);
}

#[test]
fn the_policy_rejects_foreign_crates_and_default_features() {
    let report = deps::check(&fixture("bad-deps"), &[]);
    assert_eq!(report.disallowed, vec!["leftpad"]);
    assert!(report.laravel_default_features);

    let report = deps::check(&fixture("bad-deps"), &["leftpad"]);
    assert_eq!(report.disallowed, Vec::<String>::new());
}

#[test]
#[should_panic(expected = "default-features = false")]
fn the_policy_assertion_fails_loudly() {
    deps::assert_runtime_deps_allowed(&fixture("bad-deps"), &["leftpad"]);
}

#[test]
fn manifest_problems_are_listed() {
    let problems = manifest::problems(&fixture("bad-deps"));
    assert!(problems.contains(&"[lints.rust] is missing `unsafe_code = \"forbid\"`".to_owned()));
    assert!(problems.contains(&"[package] is missing `homepage`".to_owned()));
}

#[test]
fn the_manager_must_reach_every_public_action() {
    assert_eq!(
        api::actions(&fixture("api")),
        vec!["CreateComment", "DeleteComment", "PinComment"]
    );
    assert_eq!(api::unreached(&fixture("api")), vec!["PinComment"]);
}

#[test]
#[should_panic(expected = "expected 2 public actions")]
fn the_action_count_is_pinned() {
    api::assert_manager_reaches_every_action(&fixture("api"), 2);
}

#[test]
#[should_panic(expected = "PinComment")]
fn an_unreached_action_fails() {
    api::assert_manager_reaches_every_action(&fixture("api"), 3);
}

#[test]
fn matching_locales_pass_and_differences_are_named() {
    lang::assert_locales_match(&fixture("lang-ok"), &["en", "sk"]);

    let dir = Path::new(&fixture("lang-bad")).join("resources/lang");
    let problems = lang::problems(&dir, &["en", "sk"]);
    assert_eq!(
        problems,
        vec![
            "`sk` is missing `messages.only_en`",
            "`sk` has `messages.only_sk`, which `en` doesn't",
            "`sk` `messages.welcome` uses different placeholders than `en`",
        ]
    );
    assert_eq!(
        lang::placeholders("At 10:30, :Name and :count")
            .into_iter()
            .collect::<Vec<_>>(),
        vec!["count", "name"]
    );
}

#[test]
fn class_names_are_caught() {
    json::assert_no_class_names(&json!({"author": {"id": 1, "type": "user"}, "note": "a: b", "url": "https://x.y/z"}));

    let leaks = json::leaks(&json!({
        "author": {"id": 1, "type": "app::models::User"},
        "items": [{"owner_type": "App\\Models\\Team"}],
        "generic": "laravel::db::Json<Settings>",
    }));
    assert_eq!(leaks.len(), 3);
    assert!(leaks.contains(&("/items/0/owner_type".to_owned(), "App\\Models\\Team".to_owned())));
}

#[test]
#[should_panic(expected = "type names")]
fn a_class_name_fails() {
    json::assert_no_class_names(&json!({"type": "crate::Post"}));
}

#[test]
fn goldens_compare_exactly() {
    let dir = fixture("goldens");
    goldens::assert_json_matches(&dir, "contract/reference.json", &json!({"type": "post", "id": 1}));
    goldens::assert_bytes_match(&dir, "contract/token.txt", b"eyJhbGciOiJIUzI1NiJ9.e30.sig");
}

#[test]
#[should_panic(expected = "differs from golden")]
fn a_golden_mismatch_fails() {
    goldens::assert_json_matches(
        &fixture("goldens"),
        "contract/reference.json",
        &json!({"id": 2, "type": "post"}),
    );
}

#[test]
#[should_panic(expected = "parity.sh")]
fn a_missing_golden_says_how_to_copy_it() {
    goldens::bytes(&fixture("goldens"), "contract/missing.json");
}
