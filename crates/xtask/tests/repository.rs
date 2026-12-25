//! Files that the public repository must always carry.

use std::path::Path;

use sha2::{Digest, Sha256};

/// Reads a file from the repository root.
fn read(file: &str) -> Vec<u8> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    std::fs::read(&path).unwrap_or_else(|error| panic!("cannot read {file}: {error}"))
}

#[test]
fn readme_warns() {
    let readme = String::from_utf8(read("README.md")).expect("README.md is not UTF-8");
    // Line wrapping and quote marks must not matter.
    let words = readme
        .lines()
        .flat_map(|line| line.trim_start_matches('>').split_whitespace())
        .collect::<Vec<_>>()
        .join(" ");
    assert!(words.contains(
        "The format is not frozen, and Capsella must not yet hold the only copy of your passwords."
    ));
}

/// The digests are those of the texts published by apache.org and gnu.org.
#[test]
fn license_texts_are_exact() {
    for (file, expected) in [
        (
            "LICENSE-APACHE",
            "cfc7749b96f63bd31c3c42b5c471bf756814053e847c10f3eb003417bc523d30",
        ),
        (
            "LICENSE-GPL",
            "3972dc9744f6499f0f9b2dbf76696f2ae7ad8af9b23dde66d6af86c9dfb36986",
        ),
    ] {
        let digest: String = Sha256::digest(read(file))
            .iter()
            .map(|byte| format!("{byte:02x}"))
            .collect();
        assert_eq!(digest, expected, "{file}");
    }
}
