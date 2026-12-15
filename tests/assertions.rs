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
    // `toml` parses manifests for `manifest`. Not in laravel-rust's tree, allowed because this
    // crate is dev-only: no application ever compiles it (the dev-only carve-out).
    deps::assert_runtime_deps_allowed(DIR, &["toml"]);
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
        vec!["Name", "count"]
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
#[should_panic(expected = "./parity.sh --rust --sync <pkg>")]
fn a21_a_missing_golden_names_the_sync_command() {
    goldens::bytes(&fixture("goldens"), "contract/missing.json");
}

#[test]
fn b10_class_names_inside_text_keys_and_wrappers_leak() {
    let payloads = [
        json!({"message": "No query results for model [app::models::User] 5"}),
        json!({"message": "No query results for model [App\\Models\\User]."}),
        json!({"App\\Models\\User": {"id": 1}}),
        json!({"app::models::User": [1, 2]}),
        json!({"type": "&app::models::User"}),
        json!({"type": "Option<app::models::User>"}),
        json!({"type": "dyn app::contracts::Billable"}),
        json!({"type": "(app::models::User, app::models::Team)"}),
        json!({"type": "[app::models::User]"}),
        json!({"meta": "{\"type\":\"App\\\\Models\\\\User\"}"}),
        json!({"meta": "{\"type\":\"app::models::User\"}"}),
        json!({"commentable_type": "\\App\\Models\\Post"}),
    ];
    for payload in payloads {
        assert!(!json::leaks(&payload).is_empty(), "no leak found in {payload}");
    }

    let leaks = json::leaks(&json!({"app::models::User": 1}));
    assert_eq!(
        leaks,
        vec![("/app::models::User".to_owned(), "app::models::User".to_owned())]
    );
}

#[test]
fn b10_translation_keys_and_plain_text_are_not_class_names() {
    json::assert_no_class_names(&json!({
        "key": "comments::messages",
        "line": "comments::messages.posted",
        "sel": "p::first_line",
        "ipv6": "fe80::1",
        "time": "At 10:30, :Name::count",
        "path": "C:\\temp\\file",
        "type": "user",
        "commentable_type": "post",
    }));
}

#[test]
#[should_panic(expected = "nothing to check")]
fn b10_an_empty_payload_fails() {
    json::assert_no_class_names(&json!({}));
}

#[test]
#[should_panic(expected = "nothing to check")]
fn b10_a_payload_of_empty_containers_fails() {
    json::assert_no_class_names(&json!({"data": [], "meta": {}}));
}

#[test]
fn b10_a_null_value_inside_a_payload_counts() {
    json::assert_no_class_names(&json!({"deleted_at": null}));
    json::assert_no_class_names(&json!(5));
}

#[test]
fn b11_dev_dependency_features_dont_widen_the_allowed_tree() {
    let report = deps::check(&fixture("dev-features"), &[]);
    assert_eq!(report.disallowed, vec!["arbitrary"]);
}

#[test]
fn b12_a_crate_at_another_semver_version_is_not_in_the_tree() {
    let report = deps::check(&fixture("other-major"), &[]);
    assert_eq!(report.disallowed.len(), 1, "{:?}", report.disallowed);
    assert!(report.disallowed[0].starts_with("rand@0.8."), "{:?}", report.disallowed);
}

#[test]
fn b13_every_workspace_member_is_checked() {
    let report = deps::check(&fixture("members"), &[]);
    assert_eq!(report.disallowed, vec!["members-for-rust-laravel-macros: leftpad"]);

    let report = deps::check(&fixture("members/macros"), &[]);
    assert_eq!(report.disallowed, vec!["leftpad"]);
}

#[test]
fn b13_own_crates_pass_only_as_siblings_or_from_crates_io() {
    // A path dependency next to the workspace (an unpublished sibling) passes.
    let report = deps::check(&fixture("bad-deps"), &["leftpad"]);
    assert_eq!(report.disallowed, Vec::<String>::new());

    // The suffix alone doesn't make a crate ours.
    let report = deps::check(&fixture("nested/inner/app"), &[]);
    assert_eq!(report.disallowed, vec!["far-for-rust-laravel"]);
}

#[test]
fn b14_lang_values_must_be_non_empty_strings() {
    let dir = Path::new(&fixture("lang-types")).join("resources/lang");
    assert_eq!(
        lang::problems(&dir, &["en", "sk"]),
        vec![
            "`sk` `messages.a` is not a string",
            "`sk` `messages.b` is not a string",
            "`sk` `messages.c` is not a string",
            "`sk` `messages.d` is empty",
        ]
    );
}

#[test]
fn b15_comments_strings_and_use_lines_dont_reach_an_action() {
    assert_eq!(
        api::unreached(&fixture("api-comments")),
        vec!["ArchivePost", "PublishPost"]
    );
}

#[test]
fn b16_trailing_comments_and_table_form_lints_pass() {
    assert_eq!(manifest::problems(&fixture("manifest-forms")), Vec::<String>::new());
}

#[test]
fn b16_workspace_members_are_checked() {
    assert_eq!(
        manifest::problems(&fixture("members/macros")),
        vec!["[package] is missing `keywords`"]
    );
    assert_eq!(
        manifest::problems(&fixture("members")),
        vec!["macros: [package] is missing `keywords`"]
    );
}

#[test]
fn a17_placeholders_match_the_php_regex() {
    assert_ne!(lang::placeholders("Hello :name"), lang::placeholders("Ahoj :NAME"));
    assert!(lang::placeholders("Id :_id").contains("_id"));
    assert_eq!(
        lang::placeholders("a::b :x1 :1x").into_iter().collect::<Vec<_>>(),
        vec!["b", "x1"]
    );
}

#[test]
fn b14_lines_keep_every_key_and_the_reference_locale_is_checked_too() {
    let dir = Path::new(&fixture("lang-types")).join("resources/lang");
    let lines = lang::lines(&dir, "sk");
    assert_eq!(lines.get("messages.a").map(String::as_str), Some("null"));
    assert_eq!(lines.get("messages.e.f").map(String::as_str), Some("Vnorené"));

    assert_eq!(
        lang::problems(&dir, &["sk"]),
        vec![
            "`sk` `messages.a` is not a string",
            "`sk` `messages.b` is not a string",
            "`sk` `messages.c` is not a string",
            "`sk` `messages.d` is empty",
        ]
    );
    assert_eq!(lang::problems(&dir, &[]), Vec::<String>::new());
}

#[test]
#[should_panic(expected = "the language files differ")]
fn b14_a_bad_line_fails_the_assertion() {
    lang::assert_locales_match(&fixture("lang-types"), &["en", "sk"]);
}

#[test]
fn cr1_a_non_own_crate_must_come_from_crates_io() {
    let report = deps::check(&fixture("vendored"), &[]);
    assert_eq!(report.disallowed.len(), 1, "{:?}", report.disallowed);
    assert!(
        report.disallowed[0].starts_with("serde_json (") && report.disallowed[0].contains("vendor"),
        "{:?}",
        report.disallowed
    );
}

#[test]
fn cr2_an_own_suffixed_crate_needs_the_org_repository() {
    let report = deps::check(&fixture("squatter"), &[]);
    assert_eq!(report.disallowed, vec!["stranger-for-rust-laravel"]);
}

#[test]
fn cr5_default_features_turned_on_through_a_feature_are_caught() {
    let report = deps::check(&fixture("default-via-feature"), &[]);
    assert!(report.laravel_default_features);
}

#[test]
fn cr7_an_own_crate_must_sit_right_next_to_the_workspace() {
    let report = deps::check(&fixture("deep"), &[]);
    assert_eq!(report.disallowed, vec!["deep-for-rust-laravel"]);
}

#[test]
fn cr8_a_path_glued_to_a_colon_leaks() {
    for payload in [
        json!({"error": "unknown morph type:app::models::User"}),
        json!({"type": "::app::models::User"}),
        json!({"error": "type: ::app::models::User"}),
    ] {
        assert!(!json::leaks(&payload).is_empty(), "no leak found in {payload}");
    }
    // A segment of a longer path that starts with a capital isn't a path of its own.
    assert_eq!(json::leaks(&json!({"x": "Vec::new::Thing"})), Vec::new());
}

#[test]
fn cr9_workspace_members_come_from_cargo() {
    assert_eq!(
        manifest::problems(&fixture("glob-members")),
        vec![
            "crates/implicit: [package] is missing `keywords`",
            "crates/one-macros: [package] is missing `keywords`",
        ]
    );
}

#[test]
fn cr10_a_stricter_lint_level_passes() {
    assert_eq!(
        manifest::problems(&fixture("stricter-lints")),
        vec!["[lints.clippy] is missing `print_stdout = \"deny\"`"]
    );
}

#[test]
fn cr11_an_aliased_action_is_reached() {
    assert_eq!(api::unreached(&fixture("api-aliases")), vec!["PinComment"]);
}

#[test]
fn cr12_actions_are_read_as_tokens() {
    assert_eq!(api::actions(&fixture("api-tokens")), vec!["Nested", "OneLine", "Real"]);
}
