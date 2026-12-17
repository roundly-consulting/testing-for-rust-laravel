<!-- roundly-hero:start -->
<p align="center">
  <a href="https://roundly-consulting.com/open-source/docs/testing-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=testing-for-rust-laravel">
    <img src="https://raw.githubusercontent.com/roundly-consulting/testing-for-rust-laravel/main/art/hero.png" alt="Testing for Rust Laravel — Roundly open source" width="100%">
  </a>
</p>
<!-- roundly-hero:end -->

<!-- roundly-badges:start -->
<p align="center">
  <a href="https://crates.io/crates/testing-for-rust-laravel"><img src="https://img.shields.io/crates/v/testing-for-rust-laravel?style=flat-square&label=release" alt="Latest release"></a>
  <a href="https://docs.rs/testing-for-rust-laravel"><img src="https://img.shields.io/docsrs/testing-for-rust-laravel?style=flat-square&label=docs.rs" alt="docs.rs"></a>
  <a href="https://github.com/roundly-consulting/testing-for-rust-laravel/actions/workflows/run-tests.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/testing-for-rust-laravel/run-tests.yml?branch=main&style=flat-square&label=tests" alt="Tests"></a>
  <a href="https://github.com/roundly-consulting/testing-for-rust-laravel/actions/workflows/lint.yml"><img src="https://img.shields.io/github/actions/workflow/status/roundly-consulting/testing-for-rust-laravel/lint.yml?branch=main&style=flat-square&label=lint" alt="Lint"></a>
  <a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/donate-support%20our%20open%20source-F24E29?style=flat-square&logo=stripe&logoColor=white" alt="Donate"></a>
  <a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/patreon-become%20a%20patron-F96854?style=flat-square&logo=patreon&logoColor=white" alt="Patreon"></a>
  <a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=testing-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=flat-square&logo=bitcoin&logoColor=white" alt="Crypto"></a>
</p>
<!-- roundly-badges:end -->

# Testing for Rust Laravel

Test helpers for Laravel Rust packages: a test app with your provider registered, the runtime
dependency policy, golden fixtures shared with a PHP twin, `en`/`sk` translation parity, no type
names over the wire, and a check that your manager reaches every action.

## Installation

Requires Rust 1.99 and Laravel Rust 0.4.

Add it as a dev-dependency only: it's test machinery and never reaches an application.

```bash
cargo add --dev testing-for-rust-laravel
```

## Usage

Build a test application around your provider and pin the package rules, each in one line:

```rust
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
```

<!-- roundly-docs:start -->
## Documentation

The full documentation (configuration, every feature and its API, and testing) lives on our
website: **[roundly-consulting.com/open-source/docs/testing-for-rust-laravel](https://roundly-consulting.com/open-source/docs/testing-for-rust-laravel?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=testing-for-rust-laravel)**

Release notes are in [CHANGELOG.md](CHANGELOG.md). To contribute, see the
[contributing guide](https://github.com/roundly-consulting/.github/blob/main/CONTRIBUTING.md).
<!-- roundly-docs:end -->

<!-- roundly-support:start -->
## Support our work

This crate is free and open source, built and maintained by
[Roundly Consulting](https://roundly-consulting.com/open-source?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=testing-for-rust-laravel).
If it saves you time, please consider supporting our open-source work — a one-time donation, a
monthly pledge on Patreon or a crypto donation helps fund maintenance, new features and new
packages.

<a href="https://donate.stripe.com/dRmeVe8FX5PF1Qd9pXcEw00"><img src="https://img.shields.io/badge/Donate-Support%20Roundly%20open%20source-F24E29?style=for-the-badge&logo=stripe&logoColor=white" alt="Donate to Roundly open source"></a>
<a href="https://www.patreon.com/cw/roundly"><img src="https://img.shields.io/badge/Patreon-Become%20a%20patron-F96854?style=for-the-badge&logo=patreon&logoColor=white" alt="Become a patron on Patreon"></a>
<a href="https://roundly-consulting.com/support-us?utm_source=github&utm_medium=readme&utm_campaign=open-source&utm_content=testing-for-rust-laravel#crypto"><img src="https://img.shields.io/badge/Crypto-BTC%20%C2%B7%20ETH%20%C2%B7%20BNB%20%C2%B7%20SOL-F7931A?style=for-the-badge&logo=bitcoin&logoColor=white" alt="Donate crypto: BTC, ETH, BNB or SOL"></a>
<!-- roundly-support:end -->

## License

The MIT License (MIT). See [LICENSE.md](LICENSE.md).
