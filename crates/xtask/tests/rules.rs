//! The rules about dependencies: `deny.toml` and `cargo xtask rules`.

use std::fs;
use std::path::Path;
use std::process::Command;

use toml::Table;

/// Runs `cargo xtask rules` on a tree; returns its exit code and stderr.
fn xtask(root: &Path) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("rules")
        .arg(root)
        .output()
        .expect("cannot run xtask");
    let errors = String::from_utf8_lossy(&output.stderr).into_owned();
    (output.status.code(), errors)
}

/// `deny.toml` allows these licenses and crates.io, and nothing else.
#[test]
fn licenses_and_sources() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = fs::read_to_string(root.join("deny.toml")).expect("cannot read deny.toml");
    let deny: Table = toml::from_str(&text).expect("cannot parse deny.toml");
    // Whole tables, so that an added exception shows too.
    let expected: Table = toml::from_str(
        r#"
        [graph]
        all-features = true

        [licenses]
        allow = [
            "GPL-3.0-only", "Apache-2.0", "MIT", "BSD-3-Clause", "ISC",
            "CC0-1.0", "BSL-1.0", "Unicode-3.0", "Zlib",
        ]
        include-dev = true
        unused-allowed-license = "allow"

        [sources]
        unknown-registry = "deny"
        unknown-git = "deny"
        allow-registry = ["https://github.com/rust-lang/crates.io-index"]
        "#,
    )
    .expect("cannot parse the expected tables");

    for table in ["graph", "licenses", "sources"] {
        assert_eq!(deny.get(table), expected.get(table), "[{table}]");
    }
    // cargo-deny takes more exceptions from any of these files.
    for file in [
        "deny.exceptions.toml",
        ".deny.exceptions.toml",
        ".cargo/deny.exceptions.toml",
    ] {
        let found = root
            .join(file)
            .try_exists()
            .expect("cannot look for a file");
        assert!(!found, "{file} adds exceptions");
    }
}

#[test]
fn rules_pass_in_this_repository() {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("rules")
        .output()
        .expect("cannot run xtask");

    let message = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{message}");
}

#[test]
fn unreadable_metadata_is_an_error() {
    let (code, errors) = xtask(Path::new("/nonexistent"));

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("rules: cargo metadata failed"), "{errors}");
}

#[test]
fn extra_arguments_are_a_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .args(["rules", "one", "two"])
        .output()
        .expect("cannot run xtask");

    let message = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(2), "{message}");
    assert!(message.contains("usage: cargo xtask rules"), "{message}");
}
