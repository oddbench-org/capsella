//! Which crate of the workspace may depend on which.
//!
//! The rules read `cargo metadata` of the whole workspace, with all features
//! and for the `PLATFORMS`, and go by the names and folders of the crates.
//! They follow normal and build dependencies, direct and indirect, and leave
//! dev-dependencies out. A rule for a crate that is not there yet holds. The
//! `testing` rule reads what the manifests declare instead.
//!
//! It can complain about more than a release holds: all features of all members
//! count at once, and so does a feature that only a dev-dependency turns on in
//! another crate.
//!
//! What the command cannot see:
//! - a dependency for a platform or processor that `PLATFORMS` does not list;
//! - a nested crate that is not a member and that no member uses;
//! - a network crate that `NETWORK` does not name;
//! - network use through `std`, system calls, foreign libraries or a program
//!   that is run;
//! - code taken from another folder with `#[path]` or `include!`;
//! - what a build script downloads or compiles by itself;
//! - `testing` asked for on the command line of a release build;
//! - GPL code that was copied in, or that a `license` field does not name.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, ExitCode};

use serde_json::Value;

use crate::licenses::GPL_CRATES;

/// The crates that keys or records pass through.
const OFFLINE: [&str; 6] = [
    "capsella-crypto",
    "capsella-exchange",
    "capsella-format",
    "capsella-model",
    "capsella-store",
    "capsella-vault",
];

/// Crates that open connections or speak a network protocol.
const NETWORK: &str = "actix-web async-io async-net async-std attohttpc axum curl curl-sys \
    ftp h2 h3 hickory-proto hickory-resolver hyper isahc lettre libp2p libssh2-sys minreq mio \
    native-tls object_store opendal openssl quiche quinn reqwest russh rustls smol socket2 \
    ssh2 suppaftp surf tiny_http tokio tonic trust-dns-resolver tungstenite ureq warp";

/// The systems that the program is for, on each processor they are likely to
/// run on. A dependency for anything else does not count.
const PLATFORMS: [&str; 9] = [
    "aarch64-apple-darwin",
    "aarch64-apple-ios",
    "aarch64-linux-android",
    "aarch64-pc-windows-msvc",
    "aarch64-unknown-linux-gnu",
    "armv7-linux-androideabi",
    "x86_64-apple-darwin",
    "x86_64-pc-windows-msvc",
    "x86_64-unknown-linux-gnu",
];

/// A member that `applies` to must not depend on a crate that it `forbids`.
struct Rule {
    applies: fn(&Node) -> bool,
    forbids: fn(&Node) -> bool,
    broken: &'static str,
}

fn offline(node: &Node) -> bool {
    OFFLINE.contains(&node.name)
}

fn sync_or_provider(node: &Node) -> bool {
    let mut folders = node.folder.ancestors();
    node.name == "capsella-sync" || folders.any(|f| f.ends_with("crates/providers"))
}

/// Whether the license leaves no way around GPL. One that names GPL inside
/// brackets counts as such, whatever the rest of it says.
fn only_gpl(license: &str) -> bool {
    let choices = license.replace('/', " OR ");
    let mut choices = choices.split(" OR ");
    license.contains("GPL") && (license.contains('(') || choices.all(|c| c.contains("GPL")))
}

const RULES: &[Rule] = &[
    Rule {
        applies: offline,
        forbids: |to| NETWORK.split_whitespace().any(|name| name == to.name),
        broken: "a network crate in a crate that stays offline",
    },
    Rule {
        applies: offline,
        forbids: sync_or_provider,
        broken: "an offline crate must not depend on sync or a provider",
    },
    Rule {
        applies: sync_or_provider,
        forbids: |to| ["capsella-crypto", "capsella-format"].contains(&to.name),
        broken: "sync and providers must not depend on crypto or format",
    },
    Rule {
        applies: |from| from.name == "capsella-names",
        forbids: |_| true,
        broken: "names must have no dependencies",
    },
    Rule {
        applies: |from| !GPL_CRATES.contains(&from.name),
        forbids: |to| to.license.is_none_or(only_gpl),
        broken: "a library must not take code under GPL, or without a named license",
    },
];

/// A crate as the rules see it.
struct Node<'a> {
    name: &'a str,
    /// The folder of its manifest.
    folder: &'a Path,
    member: bool,
    /// Taken from a path, not from a registry or git.
    local: bool,
    license: Option<&'a str>,
    /// The ids of its normal and build dependencies.
    deps: Vec<&'a str>,
}

/// Every crate of the dependency graph, by its id.
type Crates<'a> = BTreeMap<&'a str, Node<'a>>;

fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    let found = value[key].as_array();
    found.ok_or_else(|| format!("cargo metadata has no list `{key}`"))
}

fn text<'a>(value: &'a Value, key: &str) -> Result<&'a str, String> {
    let found = value[key].as_str();
    found.ok_or_else(|| format!("cargo metadata has no string `{key}`"))
}

fn metadata(root: &Path) -> Result<Value, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let filters = PLATFORMS.map(|platform| ["--filter-platform", platform]);
    let output = Command::new(&cargo)
        .args(["metadata", "--format-version", "1", "--locked"])
        .args(filters.as_flattened())
        .args(["--all-features", "--manifest-path"])
        .arg(root.join("Cargo.toml"))
        .output()
        .map_err(|error| format!("cannot run cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cannot parse cargo metadata: {error}"))
}

fn crates(metadata: &Value) -> Result<Crates<'_>, String> {
    let members = list(metadata, "workspace_members")?;
    let mut crates = Crates::new();
    for package in list(metadata, "packages")? {
        let manifest = Path::new(text(package, "manifest_path")?);
        let node = Node {
            name: text(package, "name")?,
            folder: manifest.parent().ok_or("a manifest is in no folder")?,
            member: members.contains(&package["id"]),
            local: package["source"].is_null(),
            license: package["license"].as_str(),
            deps: Vec::new(),
        };
        crates.insert(text(package, "id")?, node);
    }
    for resolved in list(&metadata["resolve"], "nodes")? {
        let mut deps = Vec::new();
        for dep in list(resolved, "deps")? {
            if list(dep, "dep_kinds")?.iter().any(|k| k["kind"] != "dev") {
                deps.push(text(dep, "pkg")?);
            }
        }
        let node = crates.get_mut(text(resolved, "id")?);
        node.ok_or("cargo metadata resolves an unknown crate")?.deps = deps;
    }
    Ok(crates)
}

/// The shortest path from `from` to each forbidden crate that it depends on.
fn paths(crates: &Crates, from: &str, forbids: fn(&Node) -> bool) -> Vec<String> {
    let mut found = Vec::new();
    let mut seen = BTreeSet::from([from]);
    let mut queue = VecDeque::from([(from, crates[from].name.to_string())]);
    while let Some((id, path)) = queue.pop_front() {
        for &dep in &crates[id].deps {
            if !seen.insert(dep) {
                continue;
            }
            let path = format!("{path} -> {}", crates[dep].name);
            if forbids(&crates[dep]) {
                found.push(path);
            } else {
                queue.push_back((dep, path));
            }
        }
    }
    found
}

/// The rules would miss a crate that is not a member, has another name or sits
/// elsewhere. So every crate folder has to hold a member that is named after
/// it, and members, like any path crate in the workspace folder, have to be in
/// such folders.
fn folders(root: &Path, crates: &Crates) -> Result<Vec<String>, String> {
    let mut problems = Vec::new();
    for parent in ["crates", "crates/providers"] {
        let cannot_read = |error| format!("cannot read {parent}: {error}");
        let entries = match fs::read_dir(root.join(parent)) {
            Err(error) if parent != "crates" && error.kind() == ErrorKind::NotFound => continue,
            entries => entries.map_err(cannot_read)?,
        };
        for entry in entries {
            let entry = entry.map_err(cannot_read)?;
            if entry.file_type().map_err(cannot_read)?.is_file() {
                continue;
            }
            let folder = entry.path();
            if !folder
                .join("Cargo.toml")
                .try_exists()
                .map_err(cannot_read)?
            {
                continue;
            }
            let name = entry.file_name();
            let shown = format!("{parent}/{}", name.display());
            let expected = format!("capsella-{}", name.display());
            match crates.values().find(|c| c.member && c.folder == folder) {
                None => problems.push(format!(
                    "{shown}: not a member of the workspace, so no rule sees it"
                )),
                Some(found) if found.name != expected => problems.push(format!(
                    "{shown}: the crate is {}, expected {expected}",
                    found.name
                )),
                Some(_) => {}
            }
        }
    }
    let places = [root.join("crates"), root.join("crates/providers")];
    for found in crates.values() {
        let placed = found.folder.parent();
        let ours = found.member || found.local && found.folder.starts_with(root);
        if ours && !placed.is_some_and(|p| places.iter().any(|place| place == p)) {
            let shown = found.folder.strip_prefix(root).unwrap_or(found.folder);
            problems.push(format!(
                "{}: in `{}`, not in crates/<folder> or crates/providers/<folder>",
                found.name,
                shown.display()
            ));
        }
    }
    problems.sort();
    Ok(problems)
}

/// The places that turn the `testing` feature of a member on outside tests: a
/// normal or build dependency that asks for it, and any other feature that
/// does.
fn testing(metadata: &Value, crates: &Crates) -> Result<Vec<String>, String> {
    let ours = |name: &str| crates.values().any(|c| c.member && c.name == name);
    let mut problems = Vec::new();
    for package in list(metadata, "packages")? {
        let name = text(package, "name")?;
        // The released dependencies, by the key that features call them by.
        let mut released = BTreeMap::new();
        for dep in list(package, "dependencies")? {
            if dep["kind"] == "dev" {
                continue;
            }
            let to = text(dep, "name")?;
            released.insert(dep["rename"].as_str().unwrap_or(to), to);
            if ours(to) && list(dep, "features")?.iter().any(|f| f == "testing") {
                problems.push(format!("{name} -> {to}: a dependency turns on `testing`"));
            }
        }
        let features = package["features"].as_object();
        for feature in features.ok_or("cargo metadata has no features")?.keys() {
            if feature == "testing" {
                continue;
            }
            for value in list(&package["features"], feature)? {
                let value = value.as_str().ok_or("a feature lists a non-string")?;
                let on = match value.split_once('/') {
                    Some((key, "testing")) => released.get(key.trim_end_matches('?')).copied(),
                    None if value == "testing" => Some(name),
                    _ => None,
                };
                if let Some(to) = on.filter(|to| ours(to)) {
                    problems.push(format!(
                        "{name}: feature `{feature}` turns on `{to}/testing`"
                    ));
                }
            }
        }
    }
    Ok(problems)
}

/// Every broken rule; an error means that something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let metadata = metadata(root)?;
    let crates = crates(&metadata)?;
    let workspace = Path::new(text(&metadata, "workspace_root")?);
    let mut problems = folders(workspace, &crates)?;
    problems.extend(testing(&metadata, &crates)?);
    for rule in RULES {
        for (id, from) in &crates {
            if from.member && (rule.applies)(from) {
                let found = paths(&crates, id, rule.forbids);
                problems.extend(found.iter().map(|path| format!("{path}: {}", rule.broken)));
            }
        }
    }
    Ok(problems)
}

/// Runs the command on this repository, or on the tree given as the argument.
pub fn run(args: Vec<OsString>) -> ExitCode {
    let root = match args.as_slice() {
        [] => Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")),
        [root] => Path::new(root),
        _ => {
            eprintln!("usage: cargo xtask rules [<root>]");
            return ExitCode::from(2);
        }
    };
    match check(root) {
        Ok(problems) if problems.is_empty() => ExitCode::SUCCESS,
        Ok(problems) => {
            eprintln!("rules: check failed:\n  {}", problems.join("\n  "));
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("rules: {message}");
            ExitCode::FAILURE
        }
    }
}
