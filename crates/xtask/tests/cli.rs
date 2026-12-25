//! The command line of `cargo xtask`, checked through the built binary.

use std::process::Command;

#[test]
fn unknown_command_fails() {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("nope")
        .output()
        .expect("cannot run xtask");

    assert_eq!(output.status.code(), Some(2));
    let message = String::from_utf8_lossy(&output.stderr);
    assert!(message.contains("unknown command: nope"), "{message}");
    assert!(message.contains("commands:\n"), "{message}");
}
