//! Every workspace crate names its license.

use std::ffi::OsString;
use std::process::{Command, ExitCode};

use serde_json::Value;

/// The crates under GPL-3.0-only. Every other crate is Apache-2.0.
pub const GPL_CRATES: [&str; 2] = ["capsella-cli", "capsella-xtask"];
pub(crate) const GPL: &str = "GPL-3.0-only";
pub(crate) const APACHE: &str = "Apache-2.0";

/// The license the crate must name.
fn expected(name: &str) -> &'static str {
    if GPL_CRATES.contains(&name) {
        GPL
    } else {
        APACHE
    }
}

/// Checks each (name, license) pair against the expected license.
/// Lists every wrong crate; an empty list is an error.
pub fn check(crates: Vec<(String, Option<String>)>) -> Result<(), String> {
    if crates.is_empty() {
        return Err("no workspace crates found".to_string());
    }
    let mut problems = Vec::new();
    for (name, license) in &crates {
        let want = expected(name);
        match license {
            Some(found) if found == want => {}
            Some(found) => problems.push(format!(
                "{name}: license is \"{found}\", expected \"{want}\""
            )),
            None => problems.push(format!("{name}: no license, expected \"{want}\"")),
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!(
            "license check failed:\n  {}",
            problems.join("\n  ")
        ))
    }
}

/// Reads the workspace crates and their licenses from cargo metadata.
fn workspace() -> Result<Vec<(String, Option<String>)>, String> {
    let cargo = std::env::var_os("CARGO").unwrap_or_else(|| OsString::from("cargo"));
    let output = Command::new(&cargo)
        .args(["metadata", "--no-deps", "--format-version", "1", "--locked"])
        .arg("--manifest-path")
        .arg(concat!(env!("CARGO_MANIFEST_DIR"), "/../../Cargo.toml"))
        .output()
        .map_err(|error| format!("cannot run cargo metadata: {error}"))?;
    if !output.status.success() {
        return Err(format!(
            "cargo metadata failed: {}",
            String::from_utf8_lossy(&output.stderr).trim()
        ));
    }
    let metadata: Value = serde_json::from_slice(&output.stdout)
        .map_err(|error| format!("cannot parse cargo metadata: {error}"))?;
    let packages = metadata["packages"]
        .as_array()
        .ok_or("cargo metadata has no packages list")?;
    packages
        .iter()
        .map(|package| {
            let name = package["name"]
                .as_str()
                .ok_or("cargo metadata has a package without a name")?;
            let license = package["license"].as_str().map(str::to_string);
            Ok((name.to_string(), license))
        })
        .collect()
}

/// Runs the command, reads the workspace and checks it.
pub fn run(args: Vec<OsString>) -> ExitCode {
    if !args.is_empty() {
        eprintln!("usage: cargo xtask licenses");
        return ExitCode::from(2);
    }
    match workspace().and_then(check) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("licenses: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Owned pairs from literals, as `workspace` returns them.
    fn pairs(list: &[(&str, Option<&str>)]) -> Vec<(String, Option<String>)> {
        list.iter()
            .map(|(name, license)| (name.to_string(), license.map(str::to_string)))
            .collect()
    }

    #[test]
    fn right_licenses_pass() {
        let crates = [
            ("capsella-cli", Some("GPL-3.0-only")),
            ("capsella-xtask", Some("GPL-3.0-only")),
            ("capsella-crypto", Some("Apache-2.0")),
        ];
        assert_eq!(check(pairs(&crates)), Ok(()));
    }

    #[test]
    fn gpl_library_is_reported_by_name() {
        let crates = [
            ("capsella-crypto", Some("GPL-3.0-only")),
            ("capsella-cli", Some("GPL-3.0-only")),
        ];
        let message = check(pairs(&crates)).unwrap_err();
        assert!(message.contains("capsella-crypto"), "{message}");
        assert!(!message.contains("capsella-cli"), "{message}");
    }

    #[test]
    fn apache_cli_is_reported_by_name() {
        let crates = [("capsella-cli", Some("Apache-2.0"))];
        let message = check(pairs(&crates)).unwrap_err();
        assert!(message.contains("capsella-cli"), "{message}");
        assert!(message.contains("GPL-3.0-only"), "{message}");
        assert!(message.contains("Apache-2.0"), "{message}");
    }

    #[test]
    fn missing_license_is_reported_by_name() {
        let crates = [("capsella-store", None)];
        let message = check(pairs(&crates)).unwrap_err();
        assert!(message.contains("capsella-store"), "{message}");
        assert!(message.contains("Apache-2.0"), "{message}");
    }

    #[test]
    fn every_wrong_crate_is_listed() {
        let crates = [
            ("capsella-crypto", None),
            ("capsella-cli", Some("Apache-2.0")),
            ("capsella-model", Some("Apache-2.0")),
        ];
        let message = check(pairs(&crates)).unwrap_err();
        assert!(message.contains("capsella-crypto"), "{message}");
        assert!(message.contains("capsella-cli"), "{message}");
        assert!(!message.contains("capsella-model"), "{message}");
    }

    #[test]
    fn empty_list_is_an_error() {
        assert!(check(pairs(&[])).is_err());
    }
}
