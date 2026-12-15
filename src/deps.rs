//! The runtime dependency policy.
//!
//! Everything a package brings into an application at runtime must be one of:
//!
//! - `laravel-rust` itself, with `default-features = false`;
//! - a crate in `laravel-rust`'s own tree with **all** its features on, at a semver-compatible
//!   version (`rand 0.8` is not "in the tree" when the tree holds `rand 0.9` and `0.10`), so a
//!   package adds no supply chain an application can't already compile;
//! - one of our own crates (`*-for-rust-laravel`, and their `*-for-rust-laravel-macros`
//!   companions), from crates.io or as a path dependency right next to the workspace (an
//!   unpublished sibling, `path = "../<crate>"`, or `../<crate>/macros` for a macros crate). The
//!   suffix alone doesn't make a crate ours: its `repository` must be
//!   `https://github.com/roundly-consulting/<crate>` (the main crate's for `-macros`);
//! - a crate named in `also_allow`, argued at the call site. Its own dependencies come with it.
//!
//! Every crate but an `also_allow` one must come from crates.io (or be one of our siblings): a
//! git or path copy of a crate in the tree is a different crate.
//!
//! The check covers the package's whole runtime closure with every feature on: its
//! `[dependencies]` and theirs, resolved without dev-dependencies, so a dev-dependency that turns
//! on a feature can't make a crate look allowed. Every workspace member is checked (a `macros/`
//! crate ships to crates.io on its own). `[dev-dependencies]` and `[build-dependencies]` are not
//! checked.
//!
//! It runs `cargo metadata` and `cargo tree`. `laravel-rust`'s full tree is resolved in a scratch
//! crate under the package's target folder, starting from the package's own `Cargo.lock` (and
//! again whenever that lock changes), which needs the crates.io index the first time. Only the
//! `laravel-rust` versions in the members' runtime trees count, not one a dev-dependency brings.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::fs::File;
use std::hash::{DefaultHasher, Hash, Hasher};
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
    /// `laravel-rust`'s tree, `name@version` when only semver-incompatible versions are,
    /// `name (<source>)` when a crate of the tree comes from anywhere but crates.io, and an own-suffixed crate
    /// that is neither ours from crates.io nor a sibling path. Another workspace
    /// member's findings are prefixed with its name (`comments-for-rust-laravel-macros: leftpad`).
    pub disallowed: Vec<String>,
    /// Whether a workspace member depends on `laravel-rust` with its default features left on,
    /// or turns them on through its own `default` feature.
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

    let trees: Vec<(&Value, Tree)> = members
        .iter()
        .map(|member| {
            let name = member["name"].as_str().unwrap_or_default();
            let version = member["version"].as_str().unwrap_or_default();
            (*member, runtime_tree(manifest_dir, &format!("{name}@{version}")))
        })
        .collect();
    let laravel_versions: BTreeSet<&str> = trees
        .iter()
        .flat_map(|(_, tree)| tree.nodes())
        .filter(|node| node.name == "laravel-rust" && node.source.is_none())
        .map(|node| node.version.as_str())
        .collect();
    let allowed = allowed_tree(&metadata, &packages, &laravel_versions);
    let allowed_names: HashSet<&str> = allowed.iter().map(|(name, _)| name.as_str()).collect();

    let mut report = Report::default();
    let mut disallowed = BTreeSet::new();

    for (member, tree) in &trees {
        let prefix = if member["id"] == checked["id"] {
            String::new()
        } else {
            format!("{}: ", member["name"].as_str().unwrap_or_default())
        };

        report.laravel_default_features |= laravel_default_features(member);

        let mut stack = tree.root.as_ref().map_or_else(Vec::new, |root| tree.children(root));
        let mut seen = HashSet::new();

        while let Some(node) = stack.pop() {
            if !seen.insert(node.clone())
                || member_names.contains(node.name.as_str())
                || also_allow.contains(&node.name.as_str())
            {
                continue;
            }

            let ok = if is_own(&node.name) {
                own_crate_ok(&packages, &node, &siblings)
            } else {
                node.source.is_none() && allowed.contains(&(node.name.clone(), compatible(&node.version)))
            };

            if ok {
                stack.extend(tree.children(&node));
            } else if is_own(&node.name) || !allowed_names.contains(node.name.as_str()) {
                disallowed.insert(format!("{prefix}{}", node.name));
            } else if let Some(source) = &node.source {
                disallowed.insert(format!("{prefix}{} ({source})", node.name));
            } else {
                disallowed.insert(format!("{prefix}{}@{}", node.name, node.version));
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

/// A package in a `cargo tree`, as `name` + `version` + where it comes from.
#[derive(Debug, Clone, PartialEq, Eq, Hash, PartialOrd, Ord)]
struct Node {
    name: String,
    version: String,
    /// `None` for crates.io; otherwise what `cargo tree` prints in brackets: a path, a git URL,
    /// `registry <url>`.
    source: Option<String>,
}

impl Node {
    #[cfg(test)]
    fn new(name: &str, version: &str, source: Option<&str>) -> Self {
        Self {
            name: name.to_owned(),
            version: version.to_owned(),
            source: source.map(str::to_owned),
        }
    }

    /// A `cargo tree --format {p}` line without its depth: `name vX.Y.Z [(proc-macro)] [(source)] [(*)]`.
    fn parse(line: &str) -> Option<Self> {
        let (name, rest) = line.trim().split_once(' ').unwrap_or((line.trim(), ""));
        let rest = rest.strip_prefix('v')?;
        let (version, mut rest) = rest.split_once(' ').unwrap_or((rest, ""));
        loop {
            rest = rest.trim();
            // `cargo tree` prints `(proc-macro)` before the source, and `(*)` last.
            if let Some(other) = rest
                .strip_prefix("(proc-macro)")
                .or_else(|| rest.strip_suffix("(*)"))
                .or_else(|| rest.strip_suffix("(proc-macro)"))
            {
                rest = other;
            } else {
                break;
            }
        }
        let source = rest
            .strip_prefix('(')
            .and_then(|rest| rest.strip_suffix(')'))
            .filter(|source| !source.is_empty())
            .map(str::to_owned);
        (!name.is_empty() && !version.is_empty()).then(|| Self {
            name: name.to_owned(),
            version: version.to_owned(),
            source,
        })
    }
}

/// A dependency graph read from `cargo tree --prefix depth`.
#[derive(Debug, Default)]
struct Tree {
    /// The package the tree was printed for (the depth-0 line).
    root: Option<Node>,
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
            if depth == 0 && tree.root.is_none() {
                tree.root = Some(node.clone());
            }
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

/// Whether `member` turns on `laravel-rust`'s default features: on the dependency itself, or
/// through its own `default` feature (`default = ["laravel-rust/default"]`, also via other
/// features of its own and under a renamed dependency).
fn laravel_default_features(member: &Value) -> bool {
    let laravel: Vec<&Value> = member["dependencies"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|dependency| dependency["kind"].is_null() && dependency["name"] == "laravel-rust")
        .collect();
    if laravel
        .iter()
        .any(|dependency| dependency["uses_default_features"].as_bool().unwrap_or(true))
    {
        return true;
    }

    let names: HashSet<&str> = laravel
        .iter()
        .map(|dependency| dependency["rename"].as_str().unwrap_or("laravel-rust"))
        .collect();
    let mut stack = vec!["default"];
    let mut seen = HashSet::new();
    while let Some(feature) = stack.pop() {
        if !seen.insert(feature) {
            continue;
        }
        for item in member["features"][feature]
            .as_array()
            .into_iter()
            .flatten()
            .filter_map(Value::as_str)
        {
            match item.split_once('/') {
                Some((dependency, "default")) if names.contains(dependency.trim_end_matches('?')) => return true,
                Some(_) => {}
                None if item.starts_with("dep:") => {}
                None => stack.push(item),
            }
        }
    }
    false
}

fn is_own(name: &str) -> bool {
    name.ends_with(OWN_SUFFIX) || name.ends_with(&format!("{OWN_SUFFIX}-macros"))
}

/// Whether an own-suffixed crate is ours: from crates.io or a sibling path ([`location_ok`]),
/// with the org's repository in its manifest.
fn own_crate_ok(packages: &[&Value], node: &Node, siblings: &Path) -> bool {
    if !location_ok(&node.name, node.source.as_deref(), siblings) {
        return false;
    }
    let main = node.name.strip_suffix("-macros").unwrap_or(&node.name);
    let repository = format!("https://github.com/roundly-consulting/{main}");
    packages
        .iter()
        .filter(|package| package["name"] == node.name.as_str() && package["version"] == node.version.as_str())
        .filter(|package| match &node.source {
            None => package["source"]
                .as_str()
                .is_some_and(|source| CRATES_IO.contains(&source)),
            Some(path) => {
                package["source"].is_null()
                    && package["manifest_path"]
                        .as_str()
                        .and_then(|manifest| Path::new(manifest).parent())
                        .is_some_and(|dir| canonical(dir) == canonical(Path::new(path)))
            }
        })
        .any(|package| {
            package["repository"]
                .as_str()
                .is_some_and(|url| url.trim_end_matches('/').trim_end_matches(".git") == repository)
        })
}

/// Where an own-suffixed crate may come from: crates.io (`cargo tree` prints no source), or the
/// folder right next to the workspace, `<siblings>/<crate>` (`<siblings>/<crate>/macros` for a
/// `-macros` crate).
fn location_ok(name: &str, source: Option<&str>, siblings: &Path) -> bool {
    let Some(path) = source else {
        return true;
    };
    if siblings.as_os_str().is_empty() {
        return false;
    }
    let expected = match name.strip_suffix("-macros") {
        Some(main) if main.ends_with(OWN_SUFFIX) => siblings.join(main).join("macros"),
        _ => siblings.join(name),
    };
    let path = Path::new(path);
    path.is_absolute() && canonical(path) == canonical(&expected)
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

/// `laravel-rust`'s runtime tree with all its features on, as `(name, compatible version)`, for
/// each of `versions` (the ones the members' runtime trees hold).
fn allowed_tree(metadata: &Value, packages: &[&Value], versions: &BTreeSet<&str>) -> HashSet<(String, String)> {
    let seed = metadata["workspace_root"]
        .as_str()
        .map(|root| Path::new(root).join("Cargo.lock"));
    let target = metadata["target_directory"]
        .as_str()
        .map_or_else(|| std::env::temp_dir().join("target"), PathBuf::from);

    let mut allowed = HashSet::new();
    for laravel in packages.iter().filter(|package| {
        package["name"] == "laravel-rust"
            && package["version"]
                .as_str()
                .is_some_and(|version| versions.contains(version))
            && package["source"]
                .as_str()
                .is_some_and(|source| CRATES_IO.contains(&source))
    }) {
        let version = laravel["version"].as_str().unwrap_or_default();
        let mut features: Vec<&str> = laravel["features"]
            .as_object()
            .into_iter()
            .flatten()
            .map(|(feature, _)| feature.as_str())
            .collect();
        features.sort_unstable();
        let dir = scratch_dir(&target, version);
        allowed.extend(laravel_tree(&dir, version, &features, seed.as_deref()).iter().cloned());
    }
    allowed
}

/// The scratch crate for `laravel-rust` `version`, under the package's (per-user) target folder.
fn scratch_dir(target: &Path, version: &str) -> PathBuf {
    target
        .join("testing-for-rust-laravel")
        .join(format!("laravel-rust-{version}"))
}

type Allowed = Arc<HashSet<(String, String)>>;

static LARAVEL_TREES: LazyLock<Mutex<HashMap<String, Allowed>>> = LazyLock::new(Mutex::default);

/// Resolves `laravel-rust = "=<version>"` with `features` in the scratch crate at `dir` and lists
/// its runtime tree. Cached per process and seed lock.
fn laravel_tree(dir: &Path, version: &str, features: &[&str], seed_lock: Option<&Path>) -> Allowed {
    let seed = seed_lock.and_then(|seed| std::fs::read(seed).ok());
    let mut hasher = DefaultHasher::new();
    seed.hash(&mut hasher);
    let key = format!("{} {version} {} {}", dir.display(), features.join(","), hasher.finish());
    let mut cache = LARAVEL_TREES.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if let Some(tree) = cache.get(&key) {
        return Arc::clone(tree);
    }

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
    write_if_changed(&dir.join("Cargo.toml"), manifest.as_bytes());
    write_if_changed(&dir.join("src").join("lib.rs"), b"");
    if let Some(seed) = &seed {
        // Resolve from the versions the package resolved, again whenever its lock changes, so the
        // tree matches the package's (a newer crate in the package's lock that adds a dependency
        // must not make that dependency look foreign).
        refresh_seed(dir, seed);
    }

    let output = cargo_tree(dir, None);
    let tree: HashSet<(String, String)> = Tree::parse(&output)
        .nodes()
        .filter(|node| node.name != "laravel-rust-allowed-tree")
        .map(|node| (node.name.clone(), compatible(&node.version)))
        .collect();

    let tree = Arc::new(tree);
    cache.insert(key, Arc::clone(&tree));
    tree
}

/// Copies `seed` over the scratch crate's `Cargo.lock` when it differs from the seed used last.
fn refresh_seed(dir: &Path, seed: &[u8]) {
    let last = dir.join("Cargo.lock.seed");
    if std::fs::read(&last).ok().as_deref() != Some(seed) {
        write_if_changed(&dir.join("Cargo.lock"), seed);
        write_if_changed(&last, seed);
    }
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

fn write_if_changed(path: &Path, contents: &[u8]) {
    // Never write through a link someone else planted.
    assert!(
        !std::fs::symlink_metadata(path).is_ok_and(|meta| meta.file_type().is_symlink()),
        "{} is a symbolic link; refusing to write through it",
        path.display()
    );
    if std::fs::read(path).ok().as_deref() != Some(contents) {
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
        let sibling = siblings.join("comments-for-rust-laravel");
        let macros = siblings.join("comments-for-rust-laravel/macros");
        let name = "comments-for-rust-laravel";

        assert!(location_ok(name, None, &siblings));
        assert!(location_ok(name, Some(&sibling.to_string_lossy()), &siblings));
        assert!(location_ok(
            "comments-for-rust-laravel-macros",
            Some(&macros.to_string_lossy()),
            &siblings
        ));
        assert!(!location_ok(
            name,
            Some("/elsewhere/comments-for-rust-laravel"),
            &siblings
        ));
        assert!(!location_ok(
            name,
            Some("https://github.com/someone/comments-for-rust-laravel#abc"),
            &siblings
        ));
        assert!(!location_ok(
            name,
            Some("registry `https://example.com/index`"),
            &siblings
        ));
        assert!(!location_ok(name, Some(&sibling.to_string_lossy()), Path::new("")));
        // Deeper under the parent folder, or under another crate's folder name, is not a sibling.
        assert!(!location_ok(
            name,
            Some(&siblings.join("vendor/comments-for-rust-laravel").to_string_lossy()),
            &siblings
        ));
        assert!(!location_ok(
            name,
            Some(&siblings.join("tags-for-rust-laravel").to_string_lossy()),
            &siblings
        ));
    }

    #[test]
    fn the_tree_reads_depths_sources_and_repeated_subtrees() {
        let tree = Tree::parse(
            "0app v0.1.0 (/x/app)\n1a v1.0.0\n2c v0.3.1 (proc-macro)\n1b v2.0.0\n2a v1.0.0 (*)\n\
             1g v0.1.0 (proc-macro) (https://github.com/x/g#abc) (*)\nnot a line\n",
        );
        let app = Node::new("app", "0.1.0", Some("/x/app"));
        assert_eq!(tree.root.as_ref(), Some(&app));
        assert_eq!(
            tree.children(&app),
            vec![
                Node::new("a", "1.0.0", None),
                Node::new("b", "2.0.0", None),
                Node::new("g", "0.1.0", Some("https://github.com/x/g#abc")),
            ]
        );
        assert_eq!(
            tree.children(&Node::new("a", "1.0.0", None)),
            vec![Node::new("c", "0.3.1", None)]
        );
        assert_eq!(
            tree.children(&Node::new("b", "2.0.0", None)),
            vec![Node::new("a", "1.0.0", None)]
        );
        assert_eq!(tree.nodes().count(), 5);
    }

    #[test]
    fn cr3_the_scratch_crate_lives_under_the_target_folder_and_follows_the_seed() {
        let target = std::env::temp_dir().join(format!("testing-for-rust-laravel-cr3-{}", std::process::id()));
        let dir = scratch_dir(&target, "0.2.0");
        assert!(dir.starts_with(&target));

        std::fs::create_dir_all(&dir).unwrap();
        refresh_seed(&dir, b"first");
        assert_eq!(std::fs::read(dir.join("Cargo.lock")).unwrap(), b"first");
        // cargo rewrites the lock as it resolves; the same seed leaves that alone.
        std::fs::write(dir.join("Cargo.lock"), b"resolved").unwrap();
        refresh_seed(&dir, b"first");
        assert_eq!(std::fs::read(dir.join("Cargo.lock")).unwrap(), b"resolved");
        // A changed seed (`cargo update` in the package) starts over from it.
        refresh_seed(&dir, b"second");
        assert_eq!(std::fs::read(dir.join("Cargo.lock")).unwrap(), b"second");
        std::fs::remove_dir_all(&target).unwrap();
    }

    #[cfg(unix)]
    #[test]
    #[should_panic(expected = "symbolic link")]
    fn cr4_a_planted_symlink_is_never_written_through() {
        let dir = std::env::temp_dir().join(format!("testing-for-rust-laravel-cr4-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let victim = dir.join("victim");
        std::fs::write(&victim, b"keep").unwrap();
        let link = dir.join("lib.rs");
        let _ = std::fs::remove_file(&link);
        std::os::unix::fs::symlink(&victim, &link).unwrap();
        write_if_changed(&link, b"");
    }
}
