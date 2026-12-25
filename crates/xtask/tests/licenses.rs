//! The workspace licenses, checked through the built binary.

use std::process::Command;

#[test]
fn every_crate_names_its_license() {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("licenses")
        .output()
        .expect("cannot run xtask");

    let message = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{message}");
}

#[test]
fn failure_to_read_the_workspace_fails() {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("licenses")
        .env("CARGO", "/nonexistent/cargo")
        .output()
        .expect("cannot run xtask");

    assert_eq!(output.status.code(), Some(1));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("licenses: "), "{message}");
}
