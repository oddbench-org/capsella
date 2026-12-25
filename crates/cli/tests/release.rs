//! Release builds of this crate, made by running cargo.

use std::path::Path;
use std::process::{Command, Output};

/// Runs a cargo command on this crate with the release profile. The target
/// directory is inside the target folder but not the usual one, so that release
/// output stays apart from other cargo runs in the same target folder.
fn cargo_release(command: &str, args: &[&str]) -> Output {
    Command::new(env!("CARGO"))
        .args([command, "--release", "--locked", "--color", "never"])
        .args(["-p", "capsella-cli", "--target-dir"])
        .arg(Path::new(env!("CARGO_TARGET_TMPDIR")).join("release-builds"))
        .args(args)
        .output()
        .expect("cannot run cargo")
}

#[test]
fn release_fails_without_feature() {
    let output = cargo_release("build", &[]);

    let log = String::from_utf8_lossy(&output.stderr);
    assert!(!output.status.success(), "{log}");
    assert!(log.contains("error: the format is not frozen"), "{log}");
}
