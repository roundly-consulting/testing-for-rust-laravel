//! The runtime dependency policy.
//!
//! Everything a package brings into an application at runtime must be one of:
//!
//! - `laravel-rust` itself, with `default-features = false`;
//! - a crate in `laravel-rust`'s own tree with **all** its features on, at a semver-compatible
//!   version (`rand 0.8` is not "in the tree" when the tree holds `rand 0.9` and `0.10`), so a
//!   package adds no supply chain an application can't already compile;
//! - one of our own crates (`*-for-rust-laravel`, and their `*-for-rust-laravel-macros`
//!   companions), from crates.io or as a path dependency next to the workspace (an unpublished
//!   sibling, `path = "../<crate>"`). The suffix alone doesn't make a crate ours;
//! - a crate named in `also_allow`, argued at the call site. Its own dependencies come with it.
//!
//! The check covers the package's whole runtime closure with every feature on: its
//! `[dependencies]` and theirs, resolved without dev-dependencies, so a dev-dependency that turns
//! on a feature can't make a crate look allowed. Every workspace member is checked (a `macros/`
//! crate ships to crates.io on its own). `[dev-dependencies]` and `[build-dependencies]` are not
//! checked.
//!
//! It runs `cargo metadata` and `cargo tree`. `laravel-rust`'s full tree is resolved once in a
//! scratch crate under the system temp folder, which needs the crates.io index the first time.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::path::{Path, PathBuf};
use std::process::Command;
use std::sync::{Arc, LazyLock, Mutex};

use serde_json::Value;

/// The suffix our own crates carry.
pub const OWN_SUFFIX: &str = "-for-rust-laravel";

const CRATES_IO: &[&str] = &[
    "registry+https://github.com/rust-lang/crates.io-index",
    "sparse+https://index.crates.io/",
];

/// The policy's verdict on one package.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Report {
    /// Runtime dependencies the policy rejects, sorted: `name` when no version of it is in
    /// `laravel-rust`'s tree, `name@version` when only semver-incompatible versions are, and an
    /// own-suffixed crate that is neither from crates.io nor a sibling path. Another workspace
    /// member's findings are prefixed with its name (`comments-for-rust-laravel-macros: leftpad`).
    pub disallowed: Vec<String>,
    /// Whether a workspace member depends on `laravel-rust` with its default features left on.
    pub laravel_default_features: bool,
}

/// Checks the workspace of the package at `manifest_dir` and returns what the policy rejects.
///
/// # Panics
///
/// Panics when `cargo metadata` or `cargo tree` can't run or their output can't be read.
pub fn check(manifest_dir: &str, also_allow: &[&str]) -> Report {
    let metadata = metadata(manifest_dir);
    let manifest = Path::new(manifest_dir).join("Cargo.toml");
    let manifest = manifest.to_string_lossy();

    let packages: Vec<&Value> = metadata["packages"].as_array().into_iter().flatten().collect();
    let Some(checked) = packages.iter().find(|package| {
        package["manifest_path"]
            .as_str()
            .is_some_and(|path| same_file(path, &manifest))
    }) else {
        panic!("`cargo metadata` doesn't list the package at {manifest}");
    };

    let member_ids: HashSet<&str> = metadata["workspace_members"]
        .as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_str)
        .collect();
    let members: Vec<&Value> = packages
        .iter()
        .filter(|package| package["id"].as_str().is_some_and(|id| member_ids.contains(id)))
        .copied()
        .collect();
    let member_names: HashSet<&str> = members.iter().filter_map(|member| member["name"].as_str()).collect();

    let siblings = Path::new(metadata["workspace_root"].as_str().unwrap_or(manifest_dir))
        .parent()
        .map_or_else(PathBuf::new, canonical);
    let allowed = allowed_tree(&metadata, &packages);
    let allowed_names: HashSet<&str> = allowed.iter().map(|(name, _)| name.as_str()).collect();

    let mut report = Report::default();
    let mut disallowed = BTreeSet::new();

    for member in &members {
        let name = member["name"].as_str().unwrap_or_default();
        let version = member["version"].as_str().unwrap_or_default();
        let prefix = if member["id"] == checked["id"] {
            String::new()
        } else {
            format!("{name}: ")
        };

        report.laravel_default_features |= member["dependencies"]
            .as_array()
            .into_iter()
            .flatten()
            .any(|dependency| {
                dependency["kind"].is_null()
                    && dependency["name"] == "laravel-rust"
                    && dependency["uses_default_features"].as_bool().unwrap_or(true)
            });

        let tree = runtime_tree(manifest_dir, &format!("{name}@{version}"));
        let mut stack = tree.children(&Node::new(name, version));
        let mut seen = HashSet::new();

        while let Some(node) = stack.pop() {
            if !seen.insert(node.clone())
                || member_names.contains(node.name.as_str())
                || also_allow.contains(&node.name.as_str())
            {
                continue;
            }

            let verdict = if is_own(&node.name) {
                own_source_ok(&packages, &node, &siblings).then_some(())
            } else if allowed.contains(&(node.name.clone(), compatible(&node.version))) {
                Some(())
            } else {
                None
            };

            match verdict {
                Some(()) => stack.extend(tree.children(&node)),
                None if !is_own(&node.name) && allowed_names.contains(node.name.as_str()) => {
                    disallowed.insert(format!("{prefix}{}@{}", node.name, node.version));
                }
                None => {
                    disallowed.insert(format!("{prefix}{}", node.name));
                }
            }
        }
    }

    report.disallowed = disallowed.into_iter().collect();
    report
}

/// Asserts that the package at `manifest_dir` (and every member of its workspace) follows the
/// runtime dependency policy.
///
/// Pass `also_allow` for a crate the owner approved by name, with the reason in a comment.
#[track_caller]
pub fn assert_runtime_deps_allowed(manifest_dir: &str, also_allow: &[&str]) {
    let report = check(manifest_dir, also_allow);

    assert!(
        !report.laravel_default_features,
        "`laravel-rust` must be a dependency with `default-features = false`, so the package doesn't \
         force Inertia and MiniJinja on every application"
    );
    assert!(
        report.disallowed.is_empty(),
        "these runtime dependencies are not in laravel-rust's tree (at a semver-compatible version), \
         nor one of our own crates from crates.io or a sibling path: {}. Use what laravel-rust already \
         ships, or get the crate approved and pass it in `also_allow`",
        report.disallowed.join(", ")
    );
}

/// A package in a `cargo tree`, as `name` + `version`.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Node {
    name: String,
    version: String,
}

impl Node {
    fn new(name: &str, version: &str) -> Self {
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
        }
    }

    /// A `cargo tree --format {p}` line without its depth: `name vX.Y.Z [(...)]...`.
    fn parse(line: &str) -> Option<Self> {
        let mut words = line.split_whitespace();
        let name = words.next()?;
        let version = words.next()?.strip_prefix('v')?;
        Some(Self::new(name, version))
    }
}

/// A dependency graph read from `cargo tree --prefix depth`.
#[derive(Debug, Default)]
struct Tree {
    edges: BTreeMap<Node, BTreeSet<Node>>,
}

impl Tree {
    fn parse(output: &str) -> Self {
        let mut tree = Self::default();
        let mut path: Vec<Node> = Vec::new();

        for line in output.lines() {
            let digits = line.chars().take_while(char::is_ascii_digit).count();
            let Ok(depth) = line[..digits].parse::<usize>() else {
                continue;
            };
            let Some(node) = Node::parse(&line[digits..]) else {
                continue;
            };
            path.truncate(depth);
            if let Some(parent) = path.last() {
                tree.edges.entry(parent.clone()).or_default().insert(node.clone());
            }
            tree.edges.entry(node.clone()).or_default();
            path.push(node);
        }

        tree
    }

    fn children(&self, node: &Node) -> Vec<Node> {
        self.edges
            .get(node)
            .map_or_else(Vec::new, |children| children.iter().cloned().collect())
    }

    fn nodes(&self) -> impl Iterator<Item = &Node> {
        self.edges.keys()
    }
}

fn is_own(name: &str) -> bool {
    name.ends_with(OWN_SUFFIX) || name.ends_with(&format!("{OWN_SUFFIX}-macros"))
}

/// Whether an own-suffixed crate comes from crates.io, or from a path inside `siblings` (the
/// folder that holds the workspace and its sibling checkouts).
fn own_source_ok(packages: &[&Value], node: &Node, siblings: &Path) -> bool {
    packages
        .iter()
        .filter(|package| package["name"] == node.name.as_str() && package["version"] == node.version.as_str())
        .any(|package| {
            source_ok(
                package["source"].as_str(),
                package["manifest_path"].as_str().unwrap_or_default(),
                siblings,
            )
        })
}

fn source_ok(source: Option<&str>, manifest_path: &str, siblings: &Path) -> bool {
    match source {
        Some(source) => CRATES_IO.contains(&source),
        None => !siblings.as_os_str().is_empty() && canonical(Path::new(manifest_path)).starts_with(siblings),
    }
}

/// The part of a version semver compatibility is decided by: `1.2.3` → `1`, `0.10.4` → `0.10`,
/// `0.0.3` → `0.0.3`.
fn compatible(version: &str) -> String {
    let core = version.split(['-', '+']).next().unwrap_or(version);
    let mut parts = core.split('.');
    let major = parts.next().unwrap_or("0");
    let minor = parts.next().unwrap_or("0");
    let patch = parts.next().unwrap_or("0");
    if major != "0" {
        major.to_owned()
    } else if minor != "0" {
        format!("0.{minor}")
    } else {
        format!("0.0.{patch}")
    }
}

/// `laravel-rust`'s runtime tree with all its features on, as `(name, compatible version)`.
fn allowed_tree(metadata: &Value, packages: &[&Value]) -> HashSet<(String, String)> {
    let seed = metadata["workspace_root"]
        .as_str()
        .map(|root| Path::new(root).join("Cargo.lock"));

    let mut allowed = HashSet::new();
    for laravel in packages.iter().filter(|package| package["name"] == "laravel-rust") {
        let version = laravel["version"].as_str().unwrap_or_default();
        let mut features: Vec<&str> = laravel["features"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(feature, _)| feature.as_str())
            .collect();
        features.sort_unstable();
        allowed.extend(laravel_tree(version, &features, seed.as_deref()).iter().cloned());
    }
    allowed
}

type Allowed = Arc<HashSet<(String, String)>>;

static LARAVEL_TREES: LazyLock<Mutex<HashMap<String, Allowed>>> = LazyLock::new(Mutex::default);

/// Resolves `laravel-rust = "=<version>"` with `features` in a scratch crate and lists its
/// runtime tree. Cached per process; the scratch crate (and its lock file) is reused across runs.
fn laravel_tree(version: &str, features: &[&str], seed_lock: Option<&Path>) -> Allowed {
    let key = format!("{version} {}", features.join(","));
    let mut cache = LARAVEL_TREES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(tree) = cache.get(&key) {
        return Arc::clone(tree);
    }

    let dir = std::env::temp_dir()
        .join("testing-for-rust-laravel")
        .join(format!("laravel-rust-{version}"));
    std::fs::create_dir_all(dir.join("src")).unwrap_or_else(|error| panic!("can't create {}: {error}", dir.display()));

    // Another test process may be resolving the same scratch crate.
    let lock = File::create(dir.join(".lock")).unwrap_or_else(|error| panic!("can't lock {}: {error}", dir.display()));
    lock.lock()
        .unwrap_or_else(|error| panic!("can't lock {}: {error}", dir.display()));

    let features = features
        .iter()
        .map(|feature| format!("{feature:?}"))
        .collect::<Vec<_>>()
        .join(", ");
    let manifest = format!(
        "[package]\nname = \"laravel-rust-allowed-tree\"\nversion = \"0.0.0\"\nedition = \"2024\"\npublish = false\n\n\
         [dependencies]\nlaravel-rust = {{ version = \"={version}\", features = [{features}] }}\n\n[workspace]\n"
    );
    write_if_changed(&dir.join("Cargo.toml"), &manifest);
    write_if_changed(&dir.join("src").join("lib.rs"), "");
    if let Some(seed) = seed_lock
        && !dir.join("Cargo.lock").is_file()
        && seed.is_file()
    {
        // Start from versions the package already resolved, so the tree needs fewer downloads.
        let _ = std::fs::copy(seed, dir.join("Cargo.lock"));
    }

    let output = cargo_tree(&dir, None);
    let tree: HashSet<(String, String)> = Tree::parse(&output)
        .nodes()
        .filter(|node| node.name != "laravel-rust-allowed-tree")
        .map(|node| (node.name.clone(), compatible(&node.version)))
        .collect();

    let tree = Arc::new(tree);
    cache.insert(key, Arc::clone(&tree));
    tree
}

/// The normal-dependency tree of `package` (a `name@version` spec) in the workspace at
/// `manifest_dir`, every feature on, every target.
fn runtime_tree(manifest_dir: &str, package: &str) -> Tree {
    Tree::parse(&cargo_tree(Path::new(manifest_dir), Some(package)))
}

fn cargo_tree(dir: &Path, package: Option<&str>) -> String {
    let mut command = Command::new(cargo());
    command
        .args(["tree", "--edges", "normal", "--target", "all", "--prefix", "depth"])
        .args(["--format", "{p}", "--color", "never", "--manifest-path"])
        .arg(dir.join("Cargo.toml"));
    if let Some(package) = package {
        command.args(["--all-features", "--package", package]);
    }
    let output = command
        .output()
        .unwrap_or_else(|error| panic!("`cargo tree` couldn't run: {error}"));

    assert!(
        output.status.success(),
        "`cargo tree` failed in {}: {}",
        dir.display(),
        String::from_utf8_lossy(&output.stderr)
    );

    String::from_utf8_lossy(&output.stdout).into_owned()
}

fn metadata(manifest_dir: &str) -> Value {
    let output = Command::new(cargo())
        .args(["metadata", "--format-version", "1", "--all-features", "--manifest-path"])
        .arg(Path::new(manifest_dir).join("Cargo.toml"))
        .output()
        .unwrap_or_else(|error| panic!("`cargo metadata` couldn't run: {error}"));

    assert!(
        output.status.success(),
        "`cargo metadata` failed: {}",
        String::from_utf8_lossy(&output.stderr)
    );

    serde_json::from_slice(&output.stdout).unwrap_or_else(|error| panic!("`cargo metadata` output isn't JSON: {error}"))
}

fn cargo() -> String {
    std::env::var("CARGO").unwrap_or_else(|_| "cargo".to_owned())
}

fn write_if_changed(path: &Path, contents: &str) {
    if std::fs::read_to_string(path).ok().as_deref() != Some(contents) {
        std::fs::write(path, contents).unwrap_or_else(|error| panic!("can't write {}: {error}", path.display()));
    }
}

fn canonical(path: &Path) -> PathBuf {
    path.canonicalize().unwrap_or_else(|_| path.to_path_buf())
}

fn same_file(a: &str, b: &str) -> bool {
    canonical(Path::new(a)) == canonical(Path::new(b))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compatible_versions_follow_semver() {
        assert_eq!(compatible("1.2.3"), "1");
        assert_eq!(compatible("0.10.4"), "0.10");
        assert_eq!(compatible("0.0.3"), "0.0.3");
        assert_eq!(compatible("1.2.3+spec-1.1.0"), "1");
        assert_eq!(compatible("0.2.0-beta.1"), "0.2");
    }

    #[test]
    fn b13_own_crates_need_crates_io_or_a_sibling_path() {
        let siblings = canonical(Path::new(env!("CARGO_MANIFEST_DIR")).parent().unwrap_or(Path::new("/")));
        let sibling = siblings.join("comments-for-rust-laravel/Cargo.toml");

        assert!(source_ok(Some(CRATES_IO[0]), "", &siblings));
        assert!(source_ok(Some(CRATES_IO[1]), "", &siblings));
        assert!(source_ok(None, &sibling.to_string_lossy(), &siblings));
        assert!(!source_ok(
            None,
            "/elsewhere/comments-for-rust-laravel/Cargo.toml",
            &siblings
        ));
        assert!(!source_ok(
            Some("git+https://github.com/someone/comments-for-rust-laravel#abc"),
            "",
            &siblings
        ));
        assert!(!source_ok(Some("registry+https://example.com/index"), "", &siblings));
        assert!(!source_ok(None, &sibling.to_string_lossy(), Path::new("")));
    }

    #[test]
    fn the_tree_reads_depths_and_repeated_subtrees() {
        let tree = Tree::parse(
            "0app v0.1.0 (/x/app)\n1a v1.0.0\n2c v0.3.1 (proc-macro)\n1b v2.0.0\n2a v1.0.0 (*)\nnot a line\n",
        );
        assert_eq!(
            tree.children(&Node::new("app", "0.1.0")),
            vec![Node::new("a", "1.0.0"), Node::new("b", "2.0.0")]
        );
        assert_eq!(tree.children(&Node::new("a", "1.0.0")), vec![Node::new("c", "0.3.1")]);
        assert_eq!(tree.children(&Node::new("b", "2.0.0")), vec![Node::new("a", "1.0.0")]);
        assert_eq!(tree.nodes().count(), 4);
    }
}
