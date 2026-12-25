//! Which crate of the workspace may depend on which.
//!
//! The rules read `cargo metadata` of the whole workspace, with all features
//! and for every platform, and go by the names and folders of the crates.

use std::ffi::OsString;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::process::{Command, ExitCode};

use serde_json::Value;

/// A crate as the rules see it.
struct Node<'a> {
    name: &'a str,
    /// The folder of its manifest.
    folder: &'a Path,
    member: bool,
}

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
    let output = Command::new(&cargo)
        .args(["metadata", "--format-version", "1", "--locked"])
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

fn crates(metadata: &Value) -> Result<Vec<Node<'_>>, String> {
    let members = list(metadata, "workspace_members")?;
    list(metadata, "packages")?
        .iter()
        .map(|package| {
            let manifest = Path::new(text(package, "manifest_path")?);
            Ok(Node {
                name: text(package, "name")?,
                folder: manifest.parent().ok_or("a manifest is in no folder")?,
                member: members.contains(&package["id"]),
            })
        })
        .collect()
}

/// The rules would miss a crate that is not a member or has another name, so
/// every crate folder has to hold a member that is named after it.
fn folders(root: &Path, crates: &[Node]) -> Result<Vec<String>, String> {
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
            match crates.iter().find(|c| c.member && c.folder == folder) {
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
    problems.sort();
    Ok(problems)
}

/// Every broken rule; an error means that something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let metadata = metadata(root)?;
    let crates = crates(&metadata)?;
    let workspace = Path::new(text(&metadata, "workspace_root")?);
    folders(workspace, &crates)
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
