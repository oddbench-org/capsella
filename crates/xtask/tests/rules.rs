//! The rules about dependencies: `deny.toml` and `cargo xtask rules`.

use std::fs;
use std::path::Path;

use toml::Table;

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
