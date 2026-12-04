//! # Testing for Rust Laravel
//!
//! Test helpers shared by every Roundly Laravel Rust package. Add it under
//! `[dev-dependencies]` only: it's test machinery and never reaches an application.
//!
//! | Module | Checks |
//! | --- | --- |
//! | [`app`] | Builds a test application with your package's provider registered |
//! | [`deps`] | The runtime dependency policy: `laravel-rust`, crates already in its tree, our own crates |
//! | [`manifest`] | The lints and metadata every package's `Cargo.toml` keeps |
//! | [`goldens`] | Golden fixtures shared with the PHP twin, compared exactly |
//! | [`lang`] | `en` and `sk` (and any other locales) hold the same keys and placeholders |
//! | [`json`] | No class or type names over the wire |
//! | [`api`] | The manager reaches every public action |
//! | `schema` | The SQLite schema of a package's tables equals the PHP twin's (feature `schema`) |
//!
//! Each assertion panics with a message that says what's wrong and how to fix it, so a test
//! is one line:
//!
//! ```no_run
//! #[test]
//! fn runtime_dependencies_follow_the_policy() {
//!     testing_for_rust_laravel::deps::assert_runtime_deps_allowed(env!("CARGO_MANIFEST_DIR"), &[]);
//! }
//! ```

pub mod api;
pub mod app;
pub mod deps;
pub mod goldens;
pub mod json;
pub mod lang;
pub mod manifest;
#[cfg(feature = "schema")]
pub mod schema;
