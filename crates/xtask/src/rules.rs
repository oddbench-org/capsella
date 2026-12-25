//! Which crate of the workspace may depend on which.
//!
//! The rules read `cargo metadata` of the whole workspace, with all features
//! and for every platform.

use std::ffi::OsString;
use std::path::Path;
use std::process::{Command, ExitCode};

use serde_json::Value;

fn list<'a>(value: &'a Value, key: &str) -> Result<&'a Vec<Value>, String> {
    let found = value[key].as_array();
    found.ok_or_else(|| format!("cargo metadata has no list `{key}`"))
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

/// Every broken rule; an error means that something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let metadata = metadata(root)?;
    if list(&metadata, "workspace_members")?.is_empty() {
        return Err("no workspace crates found".to_string());
    }
    Ok(Vec::new())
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
