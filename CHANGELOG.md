# Changelog

All notable changes to `testing-for-rust-laravel` are documented in this file. The format follows
[Keep a Changelog](https://keepachangelog.com/en/1.1.0/) and the project uses
[Semantic Versioning](https://semver.org/).

## 0.2.0 - 2026-12-17

### Changed

- Builds on Laravel Rust 0.4 (`laravel-rust = "0.4"`). The `deps` policy check resolves laravel-rust 0.4's
  tree, so crates that 0.4 dropped from it are no longer allowed, and crates it added are.

## 0.1.0 - 2026-12-16

### Changed

- Builds on Laravel Rust 0.3 (`laravel-rust = "0.3"`); the `schema` dump reads 0.3's unified `laravel::db` API.

### Added

- CI runs the doctests (`cargo test --doc`), which `llvm-cov` skips.
- `schema` (feature `schema`): dumps a package's SQLite tables (columns, indexes, foreign keys) in the
  shape the PHP twin's contract fixture uses and asserts it against `schema.sqlite.json`.

### Fixed

- `schema::dump` and `schema::assert_matches_golden` return an error outside a running application
  instead of panicking.
- `deps`: a crate of laravel-rust's tree passed from any source; a git or path copy (`serde_json = { path = .. }`)
  fails now, reported as `name (<source>)`. An own crate is checked at the exact node's source.
- `deps`: any crate with our suffix counted as ours; its `repository` must now be the org's repo
  (`https://github.com/roundly-consulting/<crate>`, the main crate's for `-macros`).
- `deps`: laravel-rust's tree was resolved once in a shared temp folder and its lock reused forever, so a newer
  crate in the package's lock made its new dependencies look foreign. The scratch crate now lives under the
  package's target folder, re-seeded from the package's `Cargo.lock` whenever it changes, and never writes
  through a symlink.
- `deps`: `[features] default = ["laravel-rust/default"]` (also via other features or a renamed dependency) turned
  the defaults back on unnoticed. It counts as default features now.
- `deps`: a `laravel-rust` version only a dev-dependency brings widened the allowed tree. Only the versions in the
  members' runtime trees count.
- `deps`: an own crate anywhere under the workspace's parent folder passed; it must be `../<crate>` (or
  `../<crate>/macros`).
- `json`: a Rust path glued to a colon (`type:app::models::User`) or with a leading `::` wasn't caught.
- `manifest`: only explicit `[workspace] members` and a trailing `/*` glob were checked, and other globs panicked.
  Members now come from `cargo metadata` (globs, `exclude`, implicit path members).
- `manifest`: a stricter lint level (`missing_docs = "deny"`, `dbg_macro = "forbid"`) was reported as missing.
- `api`: an action imported `as` another name and called by it counted as unreached.
- `api`: actions were found by a regex: a `pub struct` in a comment or a `#[cfg(test)]` module counted, and
  `#[derive(Debug)] pub struct X;` on one line was missed. Action files are read as tokens now.

### Added

- First release: the Rust twin of [`testing-for-laravel`](https://github.com/roundly-consulting/testing-for-laravel) for Laravel Rust 0.3.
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
