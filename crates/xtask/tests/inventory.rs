//! `BORROWED.md`: which sources were judged, at which commit, and what was
//! decided about each.

use std::fs;
use std::path::{Path, PathBuf};

use capsella_xtask::borrowed::may_enter;
use capsella_xtask::inventory::{
    Item, Source, decisions, folder_of, folders, is_hash, permitted, section,
};
use sha2::{Digest, Sha256};

/// The topics of the design, each with the files that must be judged for it.
const TOPICS: [(&str, &[&str]); 17] = [
    (
        "Secret types, encryption and key derivation",
        &[
            "clatra crates/core/src/types.rs",
            "clatra crates/core/src/aead.rs",
            "clatra crates/core/src/keys.rs",
        ],
    ),
    ("Double signature", &["clatra crates/core/src/header.rs"]),
    ("X-Wing", &["clatra crates/core/src/identity.rs"]),
    ("Canonical CBOR", &["clatra crates/core/src/cbor.rs"]),
    (
        "Access file, members, roles and requests to join",
        &[
            "clatra crates/core/src/people/form.rs",
            "clatra crates/core/src/people/ring.rs",
            "clatra crates/core/src/people/request.rs",
        ],
    ),
    (
        "Ways to sign in",
        &["clatra crates/core/src/people/ways.rs"],
    ),
    (
        "Journal: header, sizes, chain and order of checks",
        &[
            "hikae crates/crypto/src/entry.rs",
            "hikae crates/wire/src/entry.rs",
            "hikae proto/entry.proto",
        ],
    ),
    (
        "Versions, conflicts and deletions",
        &[
            "hikae crates/model/src/versions.rs",
            "hikae crates/model/src/state.rs",
            "hikae crates/model/src/log.rs",
            "hikae crates/sim/src/",
        ],
    ),
    (
        "Detecting hidden entries",
        &["kamori packages/kamori-crypto/src/v2/log/"],
    ),
    (
        "Attachments: blocks and padding",
        &[
            "clatra crates/core/src/blocks.rs",
            "clatra crates/core/src/entry.rs",
            "clatra crates/core/src/file.rs",
        ],
    ),
    (
        "Writing to disk without loss, and a disk for tests",
        &[
            "clatra crates/storage/src/disk.rs",
            "clatra crates/storage/src/journal.rs",
            "clatra crates/storage/src/log.rs",
            "clatra crates/storage/src/testing.rs",
        ],
    ),
    (
        "Memory against rollback",
        &[
            "clatra crates/core/src/memory.rs",
            "clatra crates/vfs/src/state.rs",
        ],
    ),
    (
        "24 words and password rules",
        &[
            "kamori packages/kamori-crypto/src/v2/words.rs",
            "kamori packages/kamori-crypto/src/password_policy.rs",
        ],
    ),
    (
        "Fingerprints as words and as a link",
        &["clatra crates/core/src/fingerprint.rs"],
    ),
    (
        "QR code in the terminal and key store of the system",
        &[
            "clatra crates/cli/src/qr.rs",
            "clatra crates/cli/src/keys.rs",
        ],
    ),
    (
        "Fuzzing, vector check in Python and dependency bans",
        &["hikae fuzz/", "clatra tools/", "clatra deny.toml"],
    ),
    (
        "Which changes of access count",
        &["clatra crates/format-ref/src/rules.rs"],
    ),
];

fn inventory() -> String {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../BORROWED.md");
    fs::read_to_string(path).expect("cannot read BORROWED.md")
}

/// Whether the source is the file, or lies in the folder, `<project> <path>`.
fn is_in(source: &Source, place: &str) -> bool {
    let project = source.repository.trim_start_matches("oddbench-org/");
    format!("{project} {}", source.path).starts_with(place)
}

#[test]
fn every_row_of_the_design_is_listed() {
    let inventory = inventory();
    let items = decisions(&inventory).unwrap();
    for (index, (title, files)) in TOPICS.iter().enumerate() {
        let topic = format!("{}. {title}", index + 1);
        for file in *files {
            let is_judged = |item: &Item| item.topic == topic && is_in(&item.source, file);
            assert!(items.iter().any(is_judged), "{topic}: no item for {file}");
        }
    }

    for item in &items {
        let source = &item.source;
        assert!(
            ["take", "with changes", "anew"].contains(&item.decision),
            "{item:?}"
        );
        assert!(!item.reason.is_empty(), "no reason: {item:?}");
        assert!(1 <= source.first && source.first <= source.last, "{item:?}");
        // These repositories name their commits by SHA-256.
        assert!(is_hash(source.commit, 64), "not a full hash: {item:?}");
        let permitted = permitted(&inventory, source).unwrap();
        let license = if permitted {
            "Apache-2.0"
        } else {
            source.license
        };
        let to = format!("crates/{}/", item.goes_to);
        let may_take = may_enter(&to, license, source.license, permitted);
        assert!(may_take || item.decision == "anew", "{item:?}");
    }
}

/// Sources that later tasks look at, whether or not the design names them.
#[test]
fn more_sources_are_judged() {
    let inventory = inventory();
    let items = decisions(&inventory).unwrap();
    for place in [
        "kamori packages/kamori-crypto/src/v2/log/",
        "clatra crates/core/src/memory.rs",
        "clatra crates/vfs/src/state.rs",
        "clatra crates/manifest-sim/src/sync.rs",
        "clatra crates/format-ref/src/rules.rs",
        "clatra crates/storage/src/layout.rs",
        "clatra vectors/",
    ] {
        assert!(
            items.iter().any(|item| is_in(&item.source, place)),
            "no item for {place}"
        );
    }
}

/// Each source lies in a folder of `Sources` and has the license of the folder.
/// Where it is code, the tests of the folder passed.
#[test]
fn source_tests_are_recorded() {
    let inventory = inventory();
    let folders = folders(&inventory).unwrap();
    for item in decisions(&inventory).unwrap() {
        let source = &item.source;
        let folder = folder_of(&folders, source);
        let folder = folder.unwrap_or_else(|| panic!("no folder for {source:?}"));
        assert_eq!(source.license, folder.license, "{source:?}");
        let is_code = source.path.ends_with(".rs") || source.path.ends_with(".py");
        let has_passed = folder.tests.is_some_and(|(ok, bad)| ok > 0 && bad == 0);
        assert!(has_passed || !is_code, "no passed tests for {source:?}");
    }
}

/// The words of BIP-39 are not under the license of the code around them.
#[test]
fn words_have_a_license_of_their_own() {
    let inventory = inventory();
    let folders = folders(&inventory).unwrap();
    for folder in &folders {
        if ["crates/core", "crates/format-ref"].contains(&folder.path) {
            let words = format!(
                "{} {}/src/words/english.txt#L1-L1 at {}, Apache-2.0",
                folder.repository, folder.path, folder.commit
            );
            let words = Source::parse(&words).unwrap();
            assert_eq!(folder_of(&folders, &words).unwrap().license, "MIT");
        }
    }
}

/// A file of another repository, known by its digest.
struct Text<'a> {
    source: &'a str,
    sha256: &'a str,
}

impl Text<'_> {
    fn name(&self) -> &str {
        let path = self.source.split(" at ").next().unwrap_or_default();
        path.rsplit('/').next().unwrap_or_default()
    }
}

/// A list of words or passwords, and the text of its license.
struct List<'a> {
    list: Text<'a>,
    notice: Text<'a>,
}

/// Under `Lists`, each `- list: ` is followed by its `- notice: `. Both begin with
/// the source and the SHA-256 of the file, each between backquotes.
fn lists(inventory: &str) -> Vec<List<'_>> {
    let mut items = section(inventory, "Lists").unwrap().split("\n- ").skip(1);
    let mut lists = Vec::new();
    while let Some(list) = items.next() {
        let notice = items.next().expect("a list without a notice");
        let [list, notice] = [("list: `", list), ("notice: `", notice)].map(|(kind, item)| {
            let marked: Vec<&str> = item.split('`').skip(1).step_by(2).collect();
            assert!(item.starts_with(kind) && marked.len() >= 2, "{item}");
            let (source, sha256) = (marked[0], marked[1]);
            let commit = source.split([' ', ',']).nth(3).unwrap_or_default();
            let is_full = is_hash(commit, 40) || is_hash(commit, 64);
            assert!(is_full && is_hash(sha256, 64), "not a full hash: {item}");
            Text { source, sha256 }
        });
        lists.push(List { list, notice });
    }
    lists
}

fn sha256(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    digest.iter().map(|byte| format!("{byte:02x}")).collect()
}

/// Every file below `folder` with its digest, without build output and what is
/// hidden.
fn files(folder: &Path) -> Vec<(PathBuf, String)> {
    let mut files = Vec::new();
    for entry in fs::read_dir(folder).expect("cannot list a folder") {
        let entry = entry.expect("cannot list a folder");
        let name = entry.file_name();
        if name == "target" || name.as_encoded_bytes().starts_with(b".") {
            continue;
        }
        if entry.file_type().expect("no file type").is_dir() {
            files.extend(self::files(&entry.path()));
        } else {
            let bytes = fs::read(entry.path()).expect("cannot read a file");
            files.push((entry.path(), sha256(&bytes)));
        }
    }
    files
}

/// Lists that are not as recorded or lack the exact text of their license beside
/// them, and such texts without a list.
fn wrong_notices(root: &Path, lists: &[List]) -> Vec<String> {
    let files = files(root);
    let mut wrong = Vec::new();
    for (path, digest) in &files {
        let is_beside = |wanted: &str| {
            let is_wanted = |(other, found): &(PathBuf, String)| {
                other.parent() == path.parent() && found == wanted
            };
            files.iter().any(is_wanted)
        };
        let file = path.strip_prefix(root).expect("outside").display();
        let file = file.to_string().replace('\\', "/");
        for List { list, notice } in lists {
            if digest == list.sha256 {
                if !is_beside(notice.sha256) {
                    wrong.push(format!("{file} needs beside it: {}", notice.source));
                }
            } else if path.ends_with(list.name()) {
                wrong.push(format!("{file} is not {}", list.source));
            } else if digest == notice.sha256 && !is_beside(list.sha256) {
                wrong.push(format!("{file} has no list beside it"));
            }
        }
    }
    wrong.sort();
    wrong
}

/// A list needs the exact text of its license beside it, from the first day on.
#[test]
fn notices_copied() {
    let inventory = inventory();
    let recorded = lists(&inventory);
    let names: Vec<&str> = recorded.iter().map(|list| list.list.name()).collect();
    assert_eq!(names, ["english.txt", "common-passwords-15.bin"]);
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    assert_eq!(wrong_notices(&root, &recorded), [""; 0]);

    let digests = [sha256(b"zoo"), sha256(b"MIT")];
    let sample = [List {
        list: Text {
            source: "a/b words/zoo.txt at 1",
            sha256: &digests[0],
        },
        notice: Text {
            source: "a/b LICENSE at 1",
            sha256: &digests[1],
        },
    }];
    let folder = format!("notices-{}", std::process::id());
    let root = Path::new(env!("CARGO_TARGET_TMPDIR")).join(folder);
    // Each file with its text, and what is wrong.
    type Files = &'static [(&'static str, &'static str)];
    let samples: [(Files, &[&str]); 5] = [
        (&[("x/zoo.txt", "zoo"), ("x/LICENSE", "MIT")], &[]),
        (
            &[("x/zoo.txt", "zoo"), ("y/LICENSE", "MIT")],
            &[
                "x/zoo.txt needs beside it: a/b LICENSE at 1",
                "y/LICENSE has no list beside it",
            ],
        ),
        (
            &[("x/renamed", "zoo"), ("x/LICENSE", "MIT, changed")],
            &["x/renamed needs beside it: a/b LICENSE at 1"],
        ),
        (
            &[("x/zoo.txt", "zoo, changed")],
            &["x/zoo.txt is not a/b words/zoo.txt at 1"],
        ),
        (
            &[("x/LICENSE", "MIT")],
            &["x/LICENSE has no list beside it"],
        ),
    ];
    for (files, wrong) in samples {
        for (file, text) in files {
            let path = root.join(file);
            fs::create_dir_all(path.parent().expect("no parent")).expect("cannot create a folder");
            fs::write(path, text).expect("cannot write a file");
        }
        let found = wrong_notices(&root, &sample);
        fs::remove_dir_all(&root).expect("cannot remove the sample");
        assert_eq!(found, wrong, "{files:?}");
    }
}
