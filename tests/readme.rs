//! The README's usage example, as written.
//!
//! The block between the `README` markers is the README's code, character for character
//! (`the_readme_shows_this_code` pins it). Its `DIR` is a package's own manifest folder; here
//! `env!` is shadowed so it points at `tests/fixtures/readme`, a comments package with four
//! actions, `en`/`sk` lines and a token golden.

macro_rules! env {
    ("CARGO_MANIFEST_DIR") => {
        concat!(std::env!("CARGO_MANIFEST_DIR"), "/tests/fixtures/readme")
    };
}

// README:start
use laravel::testing::prelude::*;
use serde_json::json;
use testing_for_rust_laravel::{api, app, deps, goldens, json, lang, manifest};

const DIR: &str = env!("CARGO_MANIFEST_DIR");

fn create() -> Application {
    app::configure(DIR, CommentsServiceProvider).create()
}

#[laravel::test(app = create)]
async fn comments_render_without_type_names(app: Application) {
    let response = app.get("/comments/1").await;
    response.assert_ok();
    json::assert_no_class_names(&response.json());
}

#[test]
fn the_package_follows_the_rules() {
    deps::assert_runtime_deps_allowed(DIR, &[]); // laravel-rust's tree + our crates only
    manifest::assert_manifest_conforms(DIR); // lints and crates.io metadata
    lang::assert_locales_match(DIR, &["en", "sk"]); // same keys and placeholders
    api::assert_manager_reaches_every_action(DIR, 4); // pinned count
}

#[test]
fn the_token_matches_the_php_twin() {
    let token = issue_token(json!({"sub": 1}));
    goldens::assert_bytes_match(DIR, "contract/token.txt", token.as_bytes());
}
// README:end

/// The comments package the example tests: one route that renders a comment with its author as
/// a `{id, type}` reference.
struct CommentsServiceProvider;

impl laravel::foundation::ServiceProvider for CommentsServiceProvider {
    fn register(&self, app: &mut laravel::container::Registrar) {
        app.routing().web(|route| {
            route.get("/comments/1", async || {
                laravel::http::Json(json!({"id": 1, "body": "First!", "author": {"id": 7, "type": "user"}}))
            });
        });
    }
}

/// The package's token, as the PHP twin issues it for these claims.
// Owns the claims the way a real issuer's signature would.
#[allow(clippy::needless_pass_by_value)]
fn issue_token(claims: serde_json::Value) -> String {
    assert_eq!(claims, json!({"sub": 1}));
    "eyJhbGciOiJIUzI1NiJ9.eyJzdWIiOjF9.c2lnbmVk".to_owned()
}

#[test]
fn the_readme_shows_this_code() {
    let readme = include_str!("../README.md");
    let readme = readme
        .split_once("## Usage")
        .and_then(|(_, usage)| usage.split_once("```rust\n"))
        .and_then(|(_, code)| code.split_once("```"))
        .map(|(code, _)| code)
        .expect("the README has a ```rust block under ## Usage");

    let this = include_str!("readme.rs");
    let example = this
        .split_once("// README:start\n")
        .and_then(|(_, code)| code.split_once("// README:end"))
        .map(|(code, _)| code)
        .expect("the markers are in place");

    assert_eq!(readme, example, "the README's usage example and tests/readme.rs differ");
}
