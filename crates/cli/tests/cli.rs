//! The command line of `capsella`, checked through the built binary.

use std::process::{Command, Output};

fn capsella(args: &[&str]) -> Output {
    Command::new(env!("CARGO_BIN_EXE_capsella"))
        .args(args)
        .output()
        .expect("cannot run capsella")
}

#[test]
fn version_says_the_format_is_unfinished() {
    let output = capsella(&["--version"]);

    assert_eq!(output.status.code(), Some(0));
    let expected = concat!(
        "capsella ",
        env!("CARGO_PKG_VERSION"),
        " (unfinished format)\n"
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), expected);
}

#[test]
fn other_calls_fail_with_usage() {
    let calls: [&[&str]; 4] = [&[], &["nope"], &["-V"], &["--version", "more"]];
    for args in calls {
        let output = capsella(args);

        assert_eq!(output.status.code(), Some(2), "{args:?}");
        assert!(output.stdout.is_empty(), "{args:?}");
        let message = String::from_utf8_lossy(&output.stderr);
        assert_eq!(message, "usage: capsella --version\n", "{args:?}");
    }
}
