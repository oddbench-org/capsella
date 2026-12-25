//! Files that the public repository must always carry.

use std::path::Path;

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
