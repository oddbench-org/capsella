//! The rules about dependencies: `deny.toml` and `cargo xtask rules`.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use toml::Table;

/// A workspace in a temporary folder, removed when dropped. It needs no
/// network: its crates have path dependencies only, and those in `outside/`
/// stand in for crates from a registry.
struct Probe {
    folder: PathBuf,
    members: Vec<String>,
    excluded: Vec<String>,
    /// The cargo home to use instead of the usual one.
    home: Option<PathBuf>,
}

impl Probe {
    fn new(name: &str) -> Probe {
        let folder = format!("rules-{}-{name}", std::process::id());
        let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(folder);
        fs::create_dir(&folder).expect("cannot create the probe");
        Probe {
            folder,
            members: Vec::new(),
            excluded: Vec::new(),
            home: None,
        }
    }

    /// Writes a crate; `rest` is what follows the `[package]` table. It is
    /// under Apache-2.0 unless `rest` starts with a license of its own.
    fn package(&self, path: &str, name: &str, rest: &str) {
        let path = self.folder.join(path);
        fs::create_dir_all(path.join("src")).expect("cannot create a folder");
        let license = if rest.starts_with("license") {
            ""
        } else {
            "license = \"Apache-2.0\"\n"
        };
        let manifest = format!(
            "[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n\
             edition = \"2024\"\n{license}{rest}"
        );
        fs::write(path.join("Cargo.toml"), manifest).expect("cannot write a manifest");
        fs::write(path.join("src/lib.rs"), "").expect("cannot write a source");
    }

    /// A member of the workspace, `capsella-<name>` in `crates/<folder>`.
    fn member(&mut self, folder: &str, rest: &str) {
        let name = folder.rsplit('/').next().unwrap_or(folder);
        let path = format!("ws/crates/{folder}");
        self.package(&path, &format!("capsella-{name}"), rest);
        self.members.push(format!("crates/{folder}"));
    }

    /// Puts a stand-in for crates.io, with this one crate, inside the
    /// workspace, where `cargo vendor` would.
    fn vendor(&mut self, name: &str) {
        let path = format!("ws/vendor/{name}");
        self.package(&path, name, "");
        let checksum = self.folder.join(path).join(".cargo-checksum.json");
        fs::write(checksum, r#"{"files":{},"package":""}"#).expect("cannot write a checksum");
        let home = self.folder.join("home");
        fs::create_dir(&home).expect("cannot create a cargo home");
        let vendor = self.folder.join("ws/vendor");
        let config = format!(
            "[source.crates-io]\nreplace-with = \"vendor\"\n\
             [source.vendor]\ndirectory = {vendor:?}\n"
        );
        fs::write(home.join("config.toml"), config).expect("cannot write a config");
        self.home = Some(home);
    }

    /// Runs the command on the workspace; returns its exit code and stderr.
    fn run(&self) -> (Option<i32>, String) {
        let manifest = self.folder.join("ws/Cargo.toml");
        let (members, excluded) = (&self.members, &self.excluded);
        let text = format!(
            "[workspace]\nmembers = {members:?}\nexclude = {excluded:?}\nresolver = \"3\"\n"
        );
        fs::write(&manifest, text).expect("cannot write the workspace");
        let home = self.home.as_ref().map(|home| ("CARGO_HOME", home));
        let locked = Command::new(env!("CARGO"))
            .args(["generate-lockfile", "--offline", "--manifest-path"])
            .arg(&manifest)
            .envs(home)
            .output()
            .expect("cannot run cargo");
        let message = String::from_utf8_lossy(&locked.stderr);
        assert!(locked.status.success(), "{message}");
        xtask(&self.folder.join("ws"), home)
    }
}

impl Drop for Probe {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.folder);
    }
}

/// Runs `cargo xtask rules` on a tree; returns its exit code and stderr.
fn xtask(root: &Path, home: Option<(&str, &PathBuf)>) -> (Option<i32>, String) {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("rules")
        .arg(root)
        .envs(home)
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
    let (code, errors) = xtask(Path::new("/nonexistent"), None);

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

/// The rules find crates by name, so a crate that they would miss is an error.
#[test]
fn every_crate_folder_is_checked() {
    let mut probe = Probe::new("folders");
    // `store` is left out of the workspace but used by path.
    probe.package("ws/crates/store", "capsella-store", "");
    probe.excluded.push("crates/store".to_string());
    let store = r#"capsella-store = { path = "../store" }"#;
    probe.member("vault", &format!("[dependencies]\n{store}\n"));
    probe.package("ws/crates/providers/folder", "capsella-folder", "");
    probe.package("ws/crates/sync", "syncing", "");
    probe.members.push("crates/sync".to_string());

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    let expected = "crates/providers/folder: not a member of the workspace";
    assert!(errors.contains(expected), "{errors}");
    let expected = "crates/sync: the crate is syncing, expected capsella-sync";
    assert!(errors.contains(expected), "{errors}");
    let expected = "crates/store: not a member of the workspace";
    assert!(errors.contains(expected), "{errors}");
    assert!(!errors.contains("vault"), "{errors}");
}

/// Such as the files that a file manager leaves behind.
#[test]
fn a_file_among_the_crate_folders_is_no_crate() {
    let mut probe = Probe::new("stray-file");
    probe.member("vault", "");
    fs::write(probe.folder.join("ws/crates/.DS_Store"), "").expect("cannot write a file");

    let (code, errors) = probe.run();

    assert_eq!(code, Some(0), "{errors}");
}

/// The crates that stay offline reach no network crate, however they ask for it.
#[test]
fn keys_and_network_stay_apart() {
    let tokio = r#"tokio = { path = "../../../outside/tokio" }"#;
    let mut probe = Probe::new("network");
    probe.package("outside/tokio", "tokio", "");
    let through = |to| format!("[dependencies]\n{to} = {{ path = \"../{to}\" }}\n");
    probe.package("outside/inner", "inner", &through("tokio"));
    probe.package("outside/helper", "helper", &through("inner"));
    probe.member("crypto", &format!("[dependencies]\n{tokio}\n"));
    let optional = r#"tokio = { path = "../../../outside/tokio", optional = true }"#;
    probe.member("format", &format!("[dependencies]\n{optional}\n"));
    let windows = "[target.'cfg(windows)'.dependencies]";
    probe.member("model", &format!("{windows}\n{tokio}\n"));
    probe.member("store", &format!("[build-dependencies]\n{tokio}\n"));
    let indirect = r#"helper = { path = "../../../outside/helper" }"#;
    probe.member("vault", &format!("[dependencies]\n{indirect}\n"));
    let renamed = r#"net = { package = "tokio", path = "../../../outside/tokio" }"#;
    probe.member("exchange", &format!("[dependencies]\n{renamed}\n"));
    probe.member("sync", &format!("[dependencies]\n{tokio}\n"));

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    for path in [
        "capsella-crypto -> tokio",
        "capsella-format -> tokio",
        "capsella-model -> tokio",
        "capsella-store -> tokio",
        "capsella-vault -> helper -> inner -> tokio",
        "capsella-exchange -> tokio",
    ] {
        let expected = format!("{path}: a network crate in a crate that stays offline");
        assert!(errors.contains(&expected), "{path}: {errors}");
    }
    assert!(!errors.contains("capsella-sync"), "{errors}");

    let mut probe = Probe::new("network-in-tests");
    probe.package("outside/tokio", "tokio", "");
    probe.member("vault", &format!("[dev-dependencies]\n{tokio}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(0), "{errors}");
}

/// The offline crates reach `sync` and the providers in their tests only.
#[test]
fn vault_does_not_depend_on_sync() {
    let sync = r#"capsella-sync = { path = "../sync" }"#;
    let folder = r#"capsella-folder = { path = "../providers/folder" }"#;
    let mut probe = Probe::new("sync");
    probe.member("sync", "");
    probe.member("providers/folder", "");
    probe.member("vault", &format!("[dependencies]\n{sync}\n{folder}\n"));
    let vault = r#"capsella-vault = { path = "../vault" }"#;
    probe.member("exchange", &format!("[dependencies]\n{vault}\n"));

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    for path in [
        "capsella-vault -> capsella-sync",
        "capsella-vault -> capsella-folder",
        "capsella-exchange -> capsella-vault -> capsella-sync",
        "capsella-exchange -> capsella-vault -> capsella-folder",
    ] {
        let expected = format!("{path}: an offline crate must not depend on sync or a provider");
        assert!(errors.contains(&expected), "{path}: {errors}");
    }

    let mut probe = Probe::new("sync-in-tests");
    probe.member("sync", "");
    probe.member("providers/folder", "");
    probe.member("vault", &format!("[dev-dependencies]\n{sync}\n{folder}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(0), "{errors}");
}

/// What talks to a storage never sees keys or the format of the files.
#[test]
fn sync_has_no_crypto() {
    let mut probe = Probe::new("crypto");
    probe.member("crypto", "");
    let crypto = r#"capsella-crypto = { path = "../crypto" }"#;
    probe.member("format", &format!("[dependencies]\n{crypto}\n"));
    let format = r#"capsella-format = { path = "../format" }"#;
    probe.member("sync", &format!("[dependencies]\n{format}\n"));
    let crypto = r#"capsella-crypto = { path = "../../crypto" }"#;
    probe.member("providers/folder", &format!("[dependencies]\n{crypto}\n"));
    let format = r#"capsella-format = { path = "../../format" }"#;
    probe.member("providers/webdav", &format!("[dependencies]\n{format}\n"));

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    for path in [
        "capsella-sync -> capsella-format",
        "capsella-folder -> capsella-crypto",
        "capsella-webdav -> capsella-format",
    ] {
        let expected = format!("{path}: sync and providers must not depend on crypto or format");
        assert!(errors.contains(&expected), "{path}: {errors}");
    }
}

/// `names` is built from itself and the standard library alone.
#[test]
fn names_depend_on_nothing() {
    let mut probe = Probe::new("names");
    probe.package("outside/serde", "serde", "");
    let serde = r#"serde = { path = "../../../outside/serde" }"#;
    probe.member("names", &format!("[dependencies]\n{serde}\n"));

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    let expected = "capsella-names -> serde: names must have no dependencies";
    assert!(errors.contains(expected), "{errors}");

    // A crate of the workspace is a dependency too, even one that has none.
    let mut probe = Probe::new("names-on-a-member");
    probe.member("disk", "");
    let disk = r#"capsella-disk = { path = "../disk" }"#;
    probe.member("names", &format!("[dependencies]\n{disk}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(1), "{errors}");
    let expected = "capsella-names -> capsella-disk: names must have no dependencies";
    assert!(errors.contains(expected), "{errors}");

    let mut probe = Probe::new("names-in-tests");
    probe.package("outside/serde", "serde", "");
    probe.member("disk", "");
    probe.member("names", &format!("[dev-dependencies]\n{serde}\n{disk}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(0), "{errors}");
}

/// A dependency counts on the platforms of the program alone.
#[test]
fn only_listed_platforms_count() {
    let mut probe = Probe::new("other-platforms");
    probe.package("outside/tokio", "tokio", "");
    let other = "[target.'cfg(target_os = \"emscripten\")'.dependencies]\n\
                 tokio = { path = \"../tokio\" }\n";
    probe.package("outside/helper", "helper", other);
    let helper = r#"helper = { path = "../../../outside/helper" }"#;
    probe.member("vault", &format!("[dependencies]\n{helper}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(0), "{errors}");

    // Each platform has a network crate of its own, so that each shows.
    let listed = [
        ("curl", "macos", "aarch64"),
        ("h2", "macos", "x86_64"),
        ("hyper", "ios", "aarch64"),
        ("mio", "android", "aarch64"),
        ("quinn", "android", "arm"),
        ("reqwest", "windows", "x86_64"),
        ("rustls", "windows", "aarch64"),
        ("smol", "linux", "x86_64"),
        ("tokio", "linux", "aarch64"),
    ];
    let mut probe = Probe::new("listed-platforms");
    let mut manifest = String::new();
    for (name, system, processor) in listed {
        probe.package(&format!("outside/{name}"), name, "");
        let platform = format!("all(target_os = \"{system}\", target_arch = \"{processor}\")");
        manifest += &format!(
            "[target.'cfg({platform})'.dependencies]\n\
             {name} = {{ path = \"../../../outside/{name}\" }}\n"
        );
    }
    probe.member("vault", &manifest);
    let (code, errors) = probe.run();
    assert_eq!(code, Some(1), "{errors}");
    for (name, system, processor) in listed {
        let expected = format!("capsella-vault -> {name}:");
        let found = errors.contains(&expected);
        assert!(found, "{system} on {processor}: {errors}");
    }
}

/// What is at or under `crates/providers` talks to a storage, at any depth.
#[test]
fn nested_folders_hold_providers_too() {
    let mut probe = Probe::new("nested");
    probe.member("crypto", "");
    let crypto = r#"capsella-crypto = { path = "../../../crypto" }"#;
    probe.member(
        "providers/cloud/dropbox",
        &format!("[dependencies]\n{crypto}\n"),
    );
    let dropbox = r#"capsella-dropbox = { path = "../providers/cloud/dropbox" }"#;
    probe.member("vault", &format!("[dependencies]\n{dropbox}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(1), "{errors}");
    for expected in [
        "capsella-vault -> capsella-dropbox: an offline crate must not depend",
        "capsella-dropbox -> capsella-crypto: sync and providers must not depend",
    ] {
        assert!(errors.contains(expected), "{expected}: {errors}");
    }

    // A crate that sits at `crates/providers` itself is one of them.
    let mut probe = Probe::new("providers-itself");
    probe.member("crypto", "");
    let crypto = r#"capsella-crypto = { path = "../crypto" }"#;
    probe.member("providers", &format!("[dependencies]\n{crypto}\n"));
    let providers = r#"capsella-providers = { path = "../providers" }"#;
    probe.member("vault", &format!("[dependencies]\n{providers}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(1), "{errors}");
    for expected in [
        "capsella-vault -> capsella-providers: an offline crate must not depend",
        "capsella-providers -> capsella-crypto: sync and providers must not depend",
    ] {
        assert!(errors.contains(expected), "{expected}: {errors}");
    }
}

/// Rules that go by folder would miss a crate in a place of its own.
#[test]
fn crates_outside_the_crate_folders_are_reported() {
    let mut probe = Probe::new("misplaced");
    // Members outside `crates/`, and one too deep.
    for (path, name) in [
        ("libs/vault", "vault-core"),
        ("providers/dropbox", "capsella-dropbox"),
        ("crates/providers/cloud/drive", "capsella-drive"),
    ] {
        probe.package(&format!("ws/{path}"), name, "");
        probe.members.push(path.to_string());
    }
    // Left out of the workspace and reached by path only.
    probe.package("ws/crates/providers/cloud/box", "capsella-box", "");
    probe.excluded.push("crates/providers".to_string());
    let hidden = r#"capsella-box = { path = "../providers/cloud/box" }"#;
    probe.package("ws/libs/tools", "tools", "");
    probe.excluded.push("libs/tools".to_string());
    // A member may even lie outside the workspace folder.
    let back = "workspace = \"../../ws\"\n";
    probe.package("outside/stray", "capsella-stray", back);
    probe.members.push("../outside/stray".to_string());
    let tools = r#"tools = { path = "../../libs/tools" }"#;
    probe.member("cli", &format!("[dependencies]\n{hidden}\n{tools}\n"));

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    for (name, path) in [
        ("vault-core", "libs/vault"),
        ("capsella-dropbox", "providers/dropbox"),
        ("capsella-drive", "crates/providers/cloud/drive"),
        ("capsella-box", "crates/providers/cloud/box"),
        ("tools", "libs/tools"),
    ] {
        let expected = format!("{name}: in `{path}`, not in crates/<folder>");
        assert!(errors.contains(&expected), "{name}: {errors}");
    }
    let stray = errors.lines().find(|line| line.contains("capsella-stray:"));
    let stray = stray.unwrap_or_else(|| panic!("no stray: {errors}"));
    assert!(stray.contains("outside/stray`, not in crates/"), "{errors}");
    assert!(!errors.contains("capsella-cli"), "{errors}");

    // Crates of a registry are not ours, even when they are unpacked here.
    let mut probe = Probe::new("vendored");
    probe.vendor("serde");
    probe.member("cli", "[dependencies]\nserde = \"0.1.0\"\n");
    let (code, errors) = probe.run();
    assert_eq!(code, Some(0), "{errors}");
}

/// Crates that look less like network crates than they are.
#[test]
fn less_obvious_network_crates_are_known() {
    let names = [
        "ftp",
        "hickory-proto",
        "libp2p",
        "libssh2-sys",
        "openssl",
        "quiche",
        "tiny_http",
    ];
    let mut probe = Probe::new("named");
    let mut manifest = String::from("[dependencies]\n");
    for name in names {
        probe.package(&format!("outside/{name}"), name, "");
        manifest += &format!("{name} = {{ path = \"../../../outside/{name}\" }}\n");
    }
    probe.member("vault", &manifest);

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    for name in names {
        let expected = format!("capsella-vault -> {name}: a network crate");
        assert!(errors.contains(&expected), "{name}: {errors}");
    }
}

/// The `testing` features of the members are for tests, so no release has them.
#[test]
fn testing_is_not_released() {
    let feature = "[features]\ntesting = []\n";
    let disk = r#"path = "../disk""#;
    let asks = format!(r#"capsella-disk = {{ {disk}, features = ["testing"] }}"#);
    let plain = format!("capsella-disk = {{ {disk} }}");
    let mut probe = Probe::new("testing");
    probe.member("disk", feature);
    probe.member("sync", &format!("[dependencies]\n{asks}\n"));
    probe.member("store", &format!("[build-dependencies]\n{asks}\n"));
    let own = "[features]\ndefault = [\"testing\"]\ntesting = []\n";
    probe.member("model", own);
    let renamed = format!(r#"disk = {{ package = "capsella-disk", {disk}, optional = true }}"#);
    let weak = "[features]\nfast = [\"disk?/testing\"]";
    probe.member("format", &format!("[dependencies]\n{renamed}\n{weak}\n"));
    let forward = "[features]\ndefault = [\"capsella-disk/testing\"]";
    probe.member("vault", &format!("[dependencies]\n{plain}\n{forward}\n"));

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    for expected in [
        "capsella-sync -> capsella-disk: a dependency turns on `testing`",
        "capsella-store -> capsella-disk: a dependency turns on `testing`",
        "capsella-model: feature `default` turns on `capsella-model/testing`",
        "capsella-format: feature `fast` turns on `capsella-disk/testing`",
        "capsella-vault: feature `default` turns on `capsella-disk/testing`",
    ] {
        assert!(errors.contains(expected), "{expected}: {errors}");
    }

    // Tests may ask for it, `testing` may pass it on, and the feature of
    // another crate is not ours.
    let mut probe = Probe::new("testing-in-tests");
    probe.package("outside/other", "other", feature);
    probe.member("disk", feature);
    let other = r#"other = { path = "../../../outside/other", features = ["testing"] }"#;
    let forward = "[features]\ntesting = [\"capsella-disk/testing\"]\n\
                   extra = [\"other/testing\"]";
    let manifest = format!("[dependencies]\n{plain}\n{other}\n{forward}\n");
    probe.member("vault", &format!("{manifest}[dev-dependencies]\n{asks}\n"));
    let (code, errors) = probe.run();
    assert_eq!(code, Some(0), "{errors}");
}

/// A library under Apache-2.0 takes no code that is under GPL only.
#[test]
fn libraries_do_not_take_gpl() {
    let gpl = |name: &str| format!(r#"{name} = {{ path = "../../../outside/{name}" }}"#);
    let mut probe = Probe::new("gpl");
    for (name, license) in [
        ("plain", "license = \"GPL-3.0-only\""),
        ("later", "license = \"LGPL-2.1-or-later\""),
        ("both", "license = \"(MIT OR Apache-2.0) AND GPL-2.0\""),
        ("silent", "license-file = \"src/lib.rs\""),
        (
            "choice",
            "license = \"MIT OR Apache-2.0 OR LGPL-2.1-or-later\"",
        ),
        ("slash", "license = \"MIT/GPL-2.0\""),
    ] {
        probe.package(&format!("outside/{name}"), name, &format!("{license}\n"));
    }
    let all = ["plain", "later", "both", "silent", "choice", "slash"].map(gpl);
    probe.member("vault", &format!("[dependencies]\n{}\n", all.join("\n")));
    let app = format!(
        "license = \"GPL-3.0-only\"\n[dependencies]\n{}\n",
        gpl("plain")
    );
    probe.member("cli", &app);
    probe.member("xtask", &app);
    let cli = r#"capsella-cli = { path = "../cli" }"#;
    probe.member("exchange", &format!("[dependencies]\n{cli}\n"));
    probe.member("model", &format!("[dev-dependencies]\n{}\n", gpl("plain")));

    let (code, errors) = probe.run();

    assert_eq!(code, Some(1), "{errors}");
    let broken = "a library must not take code under GPL, or without a named license";
    for path in [
        "capsella-vault -> plain",
        "capsella-vault -> later",
        "capsella-vault -> both",
        "capsella-vault -> silent",
        "capsella-exchange -> capsella-cli",
    ] {
        let expected = format!("{path}: {broken}");
        assert!(errors.contains(&expected), "{path}: {errors}");
    }
    let found = errors.matches(broken).count();
    assert_eq!(found, 5, "{errors}");
}
