//! `BORROWED.md`: which sources were judged, at which commit, and what was
//! decided about each.

use std::fs;
use std::path::{Path, PathBuf};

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

/// The text between `## <title>` and the next heading of that level.
fn section<'a>(inventory: &'a str, title: &str) -> &'a str {
    let heading = format!("\n## {title}\n");
    let (_, rest) = inventory
        .split_once(&heading)
        .unwrap_or_else(|| panic!("no section {title:?} in BORROWED.md"));
    rest.split("\n## ").next().unwrap_or(rest)
}

fn is_hash(text: &str, len: usize) -> bool {
    text.len() == len && text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// Some lines of a file at a commit, written as in a provenance line:
/// `<repository> <path>#L<first>-L<last> at <commit>, <license>`.
#[derive(Debug)]
struct Source<'a> {
    repository: &'a str,
    path: &'a str,
    first: u32,
    last: u32,
    commit: &'a str,
    license: &'a str,
}

impl Source<'_> {
    fn parse(text: &str) -> Option<Source<'_>> {
        let (rest, license) = text.split_once(", ")?;
        let (rest, commit) = rest.split_once(" at ")?;
        let (file, lines) = rest.split_once("#L")?;
        let (repository, path) = file.split_once(' ')?;
        let (first, last) = lines.split_once("-L")?;
        Some(Source {
            repository,
            path,
            first: first.parse().ok()?,
            last: last.parse().ok()?,
            commit,
            license,
        })
    }

    /// Whether this is the file, or lies in the folder, `<project> <path>`.
    fn is_in(&self, place: &str) -> bool {
        let project = self.repository.trim_start_matches("oddbench-org/");
        format!("{project} {}", self.path).starts_with(place)
    }
}

/// What was decided about one source. The reason stands indented below:
/// ``- <decision>, for `<part of Capsella>`: `<source>` ``.
#[derive(Debug)]
struct Item<'a> {
    topic: &'a str,
    decision: &'a str,
    goes_to: &'a str,
    source: Source<'a>,
    reason: String,
}

impl Item<'_> {
    fn parse<'a>(topic: &'a str, line: &'a str) -> Option<Item<'a>> {
        let (decision, rest) = line.strip_prefix("- ")?.split_once(", for `")?;
        let (goes_to, source) = rest.split_once("`: `")?;
        Some(Item {
            topic,
            decision,
            goes_to,
            source: Source::parse(source.strip_suffix('`')?)?,
            reason: String::new(),
        })
    }
}

/// Every item under `Decisions`. Below its first heading, a line that is neither a
/// heading nor an item nor a reason is an error.
fn decisions(inventory: &str) -> Vec<Item<'_>> {
    let mut topic = "";
    let mut items: Vec<Item> = Vec::new();
    for line in section(inventory, "Decisions").lines() {
        if let Some(title) = line.strip_prefix("### ") {
            topic = title;
        } else if line.starts_with("- ") {
            items.push(Item::parse(topic, line).unwrap_or_else(|| panic!("unclear: {line}")));
        } else if let Some(reason) = line.strip_prefix("  ") {
            let item = items.last_mut().expect("a reason without an item");
            item.reason.push_str(reason);
        } else {
            assert!(line.is_empty() || topic.is_empty(), "unclear: {line}");
        }
    }
    items
}

#[test]
fn every_row_of_the_design_is_listed() {
    let inventory = inventory();
    let items = decisions(&inventory);
    for (index, (title, files)) in TOPICS.iter().enumerate() {
        let topic = format!("{}. {title}", index + 1);
        for file in *files {
            let is_judged = |item: &Item| item.topic == topic && item.source.is_in(file);
            assert!(items.iter().any(is_judged), "{topic}: no item for {file}");
        }
    }

    let permissions = section(&inventory, "Permissions");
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
        // Only the programs may take code under the GPL.
        let may_take = match source.license {
            "Apache-2.0" => true,
            "GPL-3.0-only" => {
                let permission = format!("- `{} {}`: ", source.repository, source.path);
                ["cli", "xtask"].contains(&item.goes_to) || permissions.contains(&permission)
            }
            _ => false,
        };
        assert!(may_take || item.decision == "anew", "{item:?}");
    }
}

/// Sources that later tasks look at, whether or not the design names them.
#[test]
fn more_sources_are_judged() {
    let inventory = inventory();
    let items = decisions(&inventory);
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
            items.iter().any(|item| item.source.is_in(place)),
            "no item for {place}"
        );
    }
}

/// A folder or a file of a source: a row of a table in `Sources`, below the
/// heading that names the repository and the commit.
struct Folder<'a> {
    repository: &'a str,
    commit: &'a str,
    path: &'a str,
    license: &'a str,
    /// How many tests passed and failed, if anything there runs by itself.
    tests: Option<(u32, u32)>,
}

impl Folder<'_> {
    fn holds(&self, source: &Source) -> bool {
        let rest = source.path.strip_prefix(self.path);
        (self.repository, self.commit) == (source.repository, source.commit)
            && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

fn folders(inventory: &str) -> Vec<Folder<'_>> {
    let mut source = ("", "");
    let mut folders = Vec::new();
    for line in section(inventory, "Sources").lines() {
        if let Some(title) = line.strip_prefix("### ") {
            source = title
                .trim_matches('`')
                .split_once("` at `")
                .unwrap_or_else(|| panic!("unclear: {line}"));
        } else if line.starts_with("| `") {
            let cells = line.trim_matches('|').split('|');
            let cells: Vec<&str> = cells.map(|cell| cell.trim().trim_matches('`')).collect();
            let [path, license, passed, failed, _ignored] = cells[..] else {
                panic!("not five cells: {line}");
            };
            folders.push(Folder {
                repository: source.0,
                commit: source.1,
                path,
                license,
                tests: passed.parse().ok().zip(failed.parse().ok()),
            });
        }
    }
    folders
}

/// Each source lies in a folder of `Sources` and has the license of the folder.
/// Where it is code, the tests of the folder passed.
#[test]
fn source_tests_are_recorded() {
    let inventory = inventory();
    let folders = folders(&inventory);
    for item in decisions(&inventory) {
        let source = &item.source;
        let folder = folders.iter().find(|folder| folder.holds(source));
        let folder = folder.unwrap_or_else(|| panic!("no folder for {source:?}"));
        assert_eq!(source.license, folder.license, "{source:?}");
        let is_code = source.path.ends_with(".rs") || source.path.ends_with(".py");
        let has_passed = folder.tests.is_some_and(|(ok, bad)| ok > 0 && bad == 0);
        assert!(has_passed || !is_code, "no passed tests for {source:?}");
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
    let mut items = section(inventory, "Lists").split("\n- ").skip(1);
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
