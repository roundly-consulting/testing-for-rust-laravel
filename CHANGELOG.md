# Changelog

All notable changes to `testing-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## Unreleased

### Added

- CI runs the doctests (`cargo test --doc`), which `llvm-cov` skips.
- `schema` (feature `schema`): dumps a package's SQLite tables (columns, indexes, foreign keys) in the
  shape the PHP twin's contract fixture uses and asserts it against `schema.sqlite.json`.

### Fixed

- `schema::dump` and `schema::assert_matches_golden` return an error outside a running application
  instead of panicking.

## 0.1.0 - Unreleased

### Added

- First release: the Rust twin of [`testing-for-laravel`](https://github.com/roundly-consulting/testing-for-laravel) for Laravel Rust 0.2.
- `deps`: checks every workspace member's whole runtime closure (normal edges, all features,
  every target) against laravel-rust's tree with all its features, version-aware (semver
  compatible), so dev-dependency features can't widen it; own-suffixed crates pass only from
  crates.io or as a sibling path.
- `json`: checks keys too, searches inside text (prose, JSON-encoded strings, `&T`, `Option<T>`,
  `dyn`, tuples), leaves translation keys alone, and fails an empty payload, like the PHP twin.
- `lang`: placeholders use the PHP `TranslationsTest` rule (case-sensitive, a leading `_`); every
  line must be a non-empty string.
- `api`: comments, strings and `use` lines no longer count as reaching an action.
- `manifest`: parses TOML (trailing comments, table-form lints), follows workspace inheritance and
  checks every workspace member.
