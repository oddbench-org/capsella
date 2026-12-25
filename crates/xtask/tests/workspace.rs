//! Settings that every crate of the workspace relies on.

use std::path::Path;

use toml::Table;

/// Reads a TOML file from the repository root.
fn read(file: &str) -> Table {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../..")
        .join(file);
    let text = std::fs::read_to_string(&path)
        .unwrap_or_else(|error| panic!("cannot read {file}: {error}"));
    toml::from_str(&text).unwrap_or_else(|error| panic!("cannot parse {file}: {error}"))
}

#[test]
fn toolchain_is_pinned() {
    let toolchain = read("rust-toolchain.toml");
    assert_eq!(toolchain["toolchain"]["channel"].as_str(), Some("1.100"));

    let workspace = &read("Cargo.toml")["workspace"];
    let package = &workspace["package"];
    assert_eq!(package["rust-version"].as_str(), Some("1.100"));
    assert_eq!(package["edition"].as_str(), Some("2024"));
    assert_eq!(workspace["resolver"].as_str(), Some("3"));
}

#[test]
fn lints_deny_unsafe() {
    let lints = &read("Cargo.toml")["workspace"]["lints"];
    assert_eq!(lints["rust"]["unsafe_code"].as_str(), Some("deny"));

    let inherited = &read("crates/xtask/Cargo.toml")["lints"]["workspace"];
    assert_eq!(inherited.as_bool(), Some(true));
}

/// Unoptimised Argon2id takes seconds instead of a fraction of one.
#[test]
fn dependencies_are_optimised_in_tests() {
    let packages = &read("Cargo.toml")["profile"]["dev"]["package"];
    for name in ["*", "capsella-crypto"] {
        assert_eq!(packages[name]["opt-level"].as_integer(), Some(3), "{name}");
    }
}

#[test]
fn xtask_alias_runs_this_package() {
    let alias = &read(".cargo/config.toml")["alias"]["xtask"];
    assert_eq!(alias.as_str(), Some("run --package capsella-xtask --"));
}
