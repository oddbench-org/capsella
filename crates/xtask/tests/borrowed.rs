//! `cargo xtask borrowed`, checked through the built binary on repositories
//! made for each test.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output, Stdio};

/// The borrowed lines of a sample. The rest of their file is in `source_text`.
const CODE: &str = "pub fn uint(value: u64) -> [u8; 8] {\n    value.to_be_bytes()\n}\n";

/// A command that knows neither the settings of the developer nor the
/// repository around the tests.
fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    for (name, _) in std::env::vars_os() {
        if name.as_encoded_bytes().starts_with(b"GIT_") {
            command.env_remove(name);
        }
    }
    command
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null");
    for role in ["AUTHOR", "COMMITTER"] {
        command.env(format!("GIT_{role}_NAME"), "Sample");
        command.env(format!("GIT_{role}_EMAIL"), "sample@example.com");
    }
    command
}

/// A folder with this repository, `capsella`, and its sources side by side,
/// removed when dropped.
struct Sample(PathBuf);

impl Sample {
    /// Lines 3 to 5 of a file of `clatra` are here, listed and connected.
    fn new(name: &str) -> Sample {
        let folder = format!("borrowed-{}-{name}", std::process::id());
        let sample = Sample(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(folder));
        fs::create_dir(&sample.0).expect("cannot create the sample");
        sample.write("clatra/crates/core/src/cbor.rs", &source_text());
        sample.commit("clatra");

        let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
        sample.write("capsella/crates/format/Cargo.toml", "");
        sample.write("capsella/crates/format/src/lib.rs", "");
        sample.write(CBOR, &format!("{line}\n{CODE}"));
        sample.list(&[("crates/format/src/cbor.rs", &line)]);
        sample.commit("capsella");
        sample.write("capsella/crates/format/src/lib.rs", "mod cbor;\n");
        sample.commit("capsella");
        sample
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().expect("no parent")).expect("cannot create a folder");
        fs::write(path, text).expect("cannot write a file");
    }

    fn remove(&self, file: &str) {
        fs::remove_file(self.0.join(file)).expect("cannot remove a file");
    }

    fn read(&self, file: &str) -> String {
        fs::read_to_string(self.0.join(file)).expect("cannot read a file")
    }

    /// The output of git, which must succeed.
    fn git(&self, repository: &str, args: &[&str]) -> String {
        let mut git = command("git");
        git.arg("-C").arg(self.0.join(repository)).args(args);
        let output = git.stderr(Stdio::inherit()).output();
        let output = output.expect("cannot run git");
        assert!(output.status.success(), "git {args:?}");
        String::from_utf8(output.stdout).expect("not UTF-8")
    }

    /// Commits everything that is in the folder of the repository.
    fn commit(&self, repository: &str) {
        if !self.0.join(repository).join(".git").exists() {
            let init = ["init", "--quiet", "--template=", "--object-format=sha256"];
            self.git(repository, &init);
        }
        self.git(repository, &["add", "--all"]);
        self.git(repository, &["commit", "--quiet", "--message=Sample"]);
    }

    /// The provenance line for `<project> <path>#L<first>-L<last>` as it is now.
    fn line(&self, source: &str) -> String {
        let project = source.split(' ').next().unwrap_or_default();
        let commit = self.git(project, &["rev-parse", "HEAD"]);
        let commit = commit.trim();
        format!("// From oddbench-org/{source} at {commit}, Apache-2.0.")
    }

    /// Writes a `BORROWED.md` that lists these files, each with its provenance line.
    fn list(&self, copies: &[(&str, &str)]) {
        let copies = copies.iter().map(|(file, line)| {
            let line = line.replace('\n', "`\n  `");
            format!("- `{file}`: a sample.\n\n  `{line}`\n\n")
        });
        let copies: String = copies.collect();
        let mut folders = String::new();
        for (project, rows) in FOLDERS {
            if !self.0.join(project).exists() {
                continue;
            }
            let commit = self.git(project, &["rev-parse", "HEAD"]);
            let commit = commit.trim();
            folders += &format!("### `oddbench-org/{project}` at `{commit}`\n\n");
            for (folder, license) in rows {
                folders += &format!("| `{folder}` | {license} | 1 | 0 | 0 |\n");
            }
        }
        let text = format!(
            "# Borrowed code\n\n## In this repository\n\n{copies}\
             ## Permissions\n\n- `oddbench-org/clatra crates/cli/src/keys.rs`: a sample.\n\n\
             ## Sources\n\n{folders}\n\
             ## Decisions\n\nEach item is a decision.\n\n### 1. Sample\n"
        );
        self.write("capsella/BORROWED.md", &text);
    }

    fn output(&self) -> Output {
        command(env!("CARGO_BIN_EXE_capsella-xtask"))
            .arg("borrowed")
            .arg(self.0.join("capsella"))
            .output()
            .expect("cannot run xtask")
    }

    /// Runs the command; returns its exit code and stderr.
    fn run(&self) -> (Option<i32>, String) {
        let output = self.output();
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    }

    /// Asserts that the check fails and says each of these.
    fn fails(&self, expected: &[&str]) {
        let (code, errors) = self.run();
        assert_eq!(code, Some(1), "{errors}");
        for expected in expected {
            assert!(errors.contains(expected), "{expected}: {errors}");
        }
    }
}

impl Drop for Sample {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// The borrowed file.
const CBOR: &str = "capsella/crates/format/src/cbor.rs";

/// Folders of the sources, with their licenses.
const FOLDERS: [(&str, &[(&str, &str)]); 3] = [
    (
        "clatra",
        &[
            ("crates/cli", "GPL-3.0-only"),
            ("crates/core", "Apache-2.0"),
            ("crates/core/src/words", "MIT"),
            ("crates/manifest-sim", "GPL-3.0-only"),
            ("crates/xtask", "GPL-3.0-only"),
            ("deny.toml", "GPL-3.0-only"),
            ("tools/check-vectors", "GPL-3.0-only"),
            ("vectors", "GPL-3.0-only"),
        ],
    ),
    ("hikae", &[("crates/wire", "Apache-2.0")]),
    ("kamori", &[("apps/cloud-server", "AGPL-3.0-only")]),
];

/// The file that the code comes from.
fn source_text() -> String {
    format!("//! Numbers.\n\n{CODE}\nfn other() {{}}\n")
}

#[test]
fn file_without_record_fails() {
    let sample = Sample::new("file-without-record");
    assert_eq!(sample.run(), (Some(0), String::new()));

    sample.list(&[]);
    sample.fails(&["crates/format/src/cbor.rs:1: not in BORROWED.md: // From oddbench-org/clatra"]);
}

/// Only a comment is a record, and a script has comments of its own kind.
#[test]
fn only_a_comment_is_a_provenance_line() {
    let sample = Sample::new("comment");
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let texts = format!("const A: &str = \"\n{line}\n\";\nconst B: &str = r#\"\n{line}\n\"#;\n");
    sample.write("capsella/crates/format/tests/texts.rs", &texts);
    sample.git("capsella", &["add", "--all"]);
    assert_eq!(sample.run(), (Some(0), String::new()));

    let script = format!("#!/bin/sh\n{}\n", line.replace("//", "#"));
    sample.write("capsella/run.sh", &script);
    sample.git("capsella", &["add", "--all"]);
    sample.fails(&["run.sh:2: not in BORROWED.md: # From oddbench-org/clatra"]);
}

/// A line that is almost right would otherwise hide what is borrowed.
#[test]
fn misspelled_provenance_line_is_reported() {
    let sample = Sample::new("misspelled");
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let hash = "8d57c5c6585958989fffb759b589395dbf51f9bd";
    let long = format!("{hash}8d57c5c6585958989fffb759");
    let wrong = [
        line.replace("// From", "//From"),
        line.replace("// From", "/// From"),
        line.replace("// From", "// from"),
        line.replace("// From", "// Form"),
        line.replace("// From ", "// "),
        line.replace("oddbench-org/", ""),
        line.replace("#L3-L5", ""),
        line.replace("#L3-L5", "#L3"),
        line.replace(" at ", " @ "),
        line.trim_end_matches('.').to_string(),
        line.replace(", Apache-2.0", ""),
        format!("/* {} */", line.trim_start_matches("// ")),
        line.replace("oddbench-org/", "https://github.com/oddbench-org/"),
        "// From https://github.com/oddbench-org/clatra/blob/main/cbor.rs".to_string(),
        format!("// Source: https://github.com/oddbench-org/clatra/blob/{long}/cbor.rs#L1-L229"),
        format!("// From clatra crates/core/src/cbor.rs at {long}, Apache-2.0."),
        format!("// From RustCrypto/AEADs chacha20poly1305/src/lib.rs at {hash}, MIT."),
    ];
    let fine = [
        "// The order comes from clatra.",
        "// See https://github.com/oddbench-org/clatra for the reason.",
        "// Kept until oddbench-org/capsella has a release.",
        "// The order is from RFC 8949, section 4.2.1.",
        "const TEXT: &str = \"// From oddbench-org/clatra\";",
    ];
    let text = [&wrong[..], &fine.map(String::from)[..]]
        .concat()
        .join("\n");
    sample.write("capsella/crates/format/src/wrong.rs", &text);
    sample.git("capsella", &["add", "--all"]);

    let (code, errors) = sample.run();

    assert_eq!(code, Some(1), "{errors}");
    for (at, line) in wrong.iter().enumerate() {
        let place = format!(
            "wrong.rs:{}: names a source, but not as in AGENTS.md",
            at + 1
        );
        assert!(errors.contains(&place), "{line}: {errors}");
    }
    let found = errors.matches("wrong.rs:").count();
    assert_eq!(found, wrong.len(), "{errors}");
}

/// In other files a comment begins with a word such as `#`. A command or a
/// setting may name a source.
#[test]
fn only_comments_count_in_other_files() {
    let sample = Sample::new("other-files");
    sample.write(
        "capsella/sources.yml",
        "repository: oddbench-org/clatra\nrun: gh api \"repos/oddbench-org/clatra/commits\"\n\
         url: https://github.com/oddbench-org/clatra\n",
    );
    sample.git("capsella", &["add", "--all"]);
    assert_eq!(sample.run(), (Some(0), String::new()));

    let wrong = [
        "#From oddbench-org/clatra a.sh",
        "set -eu # from oddbench-org/clatra a.sh",
        "  // From oddbench-org/clatra a.ts",
        "/* From oddbench-org/clatra a.css */",
        "<!-- From oddbench-org/clatra a.html -->",
    ];
    sample.write("capsella/other.txt", &wrong.join("\n"));
    sample.git("capsella", &["add", "--all"]);
    for number in 1..=wrong.len() {
        sample.fails(&[&format!("other.txt:{number}: names a source, but not as")]);
    }
}

#[test]
fn record_without_file_fails() {
    let sample = Sample::new("record-without-file");
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let other = sample.line("clatra crates/core/src/cbor.rs#L7-L7");
    let both = format!("{line}\n{other}");
    let file = "crates/format/src/cbor.rs";
    sample.list(&[(file, &both), ("crates/format/src/gone.rs", &line)]);
    sample.fails(&[
        "BORROWED.md: `crates/format/src/cbor.rs` has no line // From oddbench-org/clatra crates/core/src/cbor.rs#L7-L7",
        "BORROWED.md: `crates/format/src/gone.rs` has no line // From",
    ]);

    sample.list(&[(file, &line), ("crates/a.rs", "")]);
    sample.fails(&["BORROWED.md: no provenance line for `crates/a.rs`"]);
    let short = "// From oddbench-org/clatra crates/core/src/cbor.rs";
    sample.list(&[(file, &format!("{line}\n{short}"))]);
    sample.fails(&[&format!("BORROWED.md: unclear:   `{short}`")]);
}

#[test]
fn item_above_the_first_heading_fails() {
    let sample = Sample::new("above-heading");
    let inventory = sample.read("capsella/BORROWED.md");
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let source = line.trim_start_matches("// From ").trim_end_matches('.');
    for mark in ["-", "*", "+", "1.", "  -", "", ">", "|"] {
        let item = format!("{mark} take, for `format`: `{source}`");
        let text = inventory.replace("### 1. Sample", &format!("{item}\n\n### 1. Sample"));
        sample.write("capsella/BORROWED.md", &text);
        sample.fails(&[&format!("BORROWED.md: unclear: {item}")]);
    }
    let hash = "8d57c5c6585958989fffb759b589395dbf51f9bdbd71dd864aac442ee94903d1";
    let item = format!("* take, for `format`: clatra crates/core/src/cbor.rs at {hash}");
    let text = inventory.replace("### 1. Sample", &format!("{item}\n\n### 1. Sample"));
    sample.write("capsella/BORROWED.md", &text);
    sample.fails(&[&format!("BORROWED.md: unclear: {item}")]);
    let text = inventory.replace("### 1. Sample", "- take: clatra cbor.rs\n\n### 1. Sample");
    sample.write("capsella/BORROWED.md", &text);
    sample.fails(&["BORROWED.md: unclear: - take: clatra cbor.rs"]);
}

#[test]
fn license_follows_the_folder() {
    const APACHE: &str = "Apache-2.0";
    const GPL: &str = "GPL-3.0-only";
    const AGPL: &str = "AGPL-3.0-only";
    let sample = Sample::new("license");
    sample.write("kamori/README.md", "");
    sample.commit("kamori");
    let mut copies = Vec::new();
    // A source, the folder it goes to, the license in the provenance line, and
    // whether the code may stand there under it.
    let cases = [
        ("clatra crates/core/src/a.rs", "crates/format", APACHE, true),
        ("clatra crates/core/src/a.rs", "crates/cli", APACHE, true),
        ("clatra crates/core/src/a.rs", "crates/format", GPL, false),
        ("clatra crates/cli/src/a.rs", "crates/cli", GPL, true),
        ("clatra crates/cli/src/a.rs", "crates/xtask", GPL, true),
        ("clatra crates/cli/src/a.rs", "crates/client", GPL, false),
        ("clatra crates/cli/src/a.rs", "crates/format", GPL, false),
        ("clatra crates/cli/src/a.rs", "crates/format", APACHE, false),
        (
            "clatra crates/manifest-sim/a.rs",
            "crates/format",
            APACHE,
            false,
        ),
        (
            "clatra crates/xtask/src/a.rs",
            "crates/format",
            APACHE,
            false,
        ),
        ("clatra tools/check-vectors/a.rs", "tools", GPL, false),
        ("clatra vectors/v1/a.json", "crates/crypto", APACHE, false),
        ("clatra deny.toml", "crates/format", APACHE, false),
        (
            "clatra crates/cli/src/keys.rs",
            "crates/platform",
            APACHE,
            true,
        ),
        (
            "clatra crates/cli/src/keys.rs",
            "crates/platform",
            GPL,
            false,
        ),
        ("clatra crates/cli/src/keys.rs", "crates/cli", GPL, true),
        (
            "clatra crates/core/src/words/english.txt",
            "crates/format",
            APACHE,
            false,
        ),
        ("clatra crates/unlisted/a.rs", "crates/cli", APACHE, false),
        ("clatra crates/corelib/a.rs", "crates/cli", APACHE, false),
        ("kamori apps/cloud-server/a.rs", "crates/cli", AGPL, false),
        ("kamori apps/cloud-server/a.rs", "crates/cli", GPL, false),
        ("kamori apps/web-frontend/a.ts", "crates/cli", AGPL, false),
        (
            "kamori apps/kamori-desktop/a.rs",
            "crates/cli",
            APACHE,
            false,
        ),
    ];
    for (at, (source, folder, license, _)) in cases.iter().enumerate() {
        let file = format!("{folder}/src/case{at}.rs");
        let line = sample.line(&format!("{source}#L1-L1"));
        let line = line.replace(APACHE, license);
        let note =
            "// The source says GPL-3.0-only; its owner allowed Apache-2.0, see BORROWED.md.";
        sample.write(&format!("capsella/{file}"), &format!("{line}\n{note}\n"));
        copies.push((file, line));
    }
    let listed: Vec<_> = copies
        .iter()
        .map(|(f, l)| (f.as_str(), l.as_str()))
        .collect();
    sample.list(&listed);
    sample.git("capsella", &["add", "--all"]);

    let (_, errors) = sample.run();

    for ((file, line), (.., may)) in copies.iter().zip(cases) {
        let wrong = errors.contains(&format!("{file}:1: the license"));
        assert_eq!(wrong, !may, "{file}: {line}: {errors}");
    }

    // Without the second line a reader sees no reason for the other license.
    let (file, line) = &copies[13];
    sample.write(&format!("capsella/{file}"), &format!("{line}\n"));
    sample.fails(&[&format!("{file}:1: the next line must be `The source says")]);

    // The rows of a newer commit say nothing about an older one.
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    sample.write("clatra/README.md", "");
    sample.commit("clatra");
    sample.list(&[("crates/format/src/cbor.rs", &line)]);
    sample.fails(&["format/src/cbor.rs:1: the license of the source is not in `Sources`"]);
}

/// Later commits may change the code, move it and split it, as long as the
/// line goes along. The first one may not differ in a single byte.
#[test]
fn copy_is_compared_at_its_commit() {
    let sample = Sample::new("compared");
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let (file, new) = ("crates/format/src/cbor.rs", "crates/format/src/cbor/new.rs");
    let text = sample.read(CBOR);
    sample.write(CBOR, &text.replace("to_be_bytes", "to_le_bytes"));
    sample.commit("capsella");
    sample.write(CBOR, &format!("mod new;\n\n{line}\npub fn one() {{}}\n"));
    sample.write(
        &format!("capsella/{new}"),
        &format!("{line}\nfn two() {{}}\n"),
    );
    sample.list(&[(file, &line), (new, &line)]);
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));

    // Two files, but one line, and only the first copy under it was compared.
    let output = String::from_utf8_lossy(&sample.output().stdout).into_owned();
    let expected = "provenance lines: 1, each compared in the commit that brought it";
    assert_eq!(output, format!("borrowed: {expected}\n"));

    let whole = sample.line("clatra crates/core/src/cbor.rs#L1-L7");
    let changed = source_text().replace("Numbers", "Numbers ");
    sample.write(&format!("capsella/{new}"), &format!("{whole}\n{changed}"));
    sample.list(&[(file, &line), (new, &whole)]);
    sample.commit("capsella");
    let commit = sample.git("capsella", &["rev-parse", "HEAD"]);
    let wrong = format!(
        "{new}:1: not an exact copy: L1 of the source differs at {new}:1 in commit {}: \
         rewrite that commit, because a later repair does not count",
        commit.trim()
    );
    sample.fails(&[&wrong]);

    // What came as another text stays another text.
    sample.write(
        &format!("capsella/{new}"),
        &format!("{whole}\n{}", source_text()),
    );
    sample.commit("capsella");
    sample.fails(&[&wrong]);
}

/// White space counts, and so does the second file of a commit.
#[test]
fn every_byte_of_every_copy_is_compared() {
    let sample = Sample::new("every-byte");
    let of = |lines: &str| sample.line(&format!("clatra crates/core/src/cbor.rs{lines}"));
    let mut copies = vec![("crates/format/src/cbor.rs", of("#L3-L5"))];
    let mut expected = Vec::new();
    let start = "//! Numbers.\n\npub fn uint(value: u64) -> [u8; 8] {\n".to_string();
    for (file, lines, text, differs) in [
        ("indent.rs", "#L3-L4", CODE.replace("    ", "\t"), "L4"),
        ("end.rs", "#L7-L7", "fn other() {}".to_string(), "L7"),
        ("blank.rs", "#L5-L7", "}\nfn other() {}\n".to_string(), "L6"),
        ("one.rs", "#L1-L3", start.clone(), ""),
        ("two.rs", "#L1-L3", start.replace("u64", "u32"), "L3"),
    ] {
        let line = of(lines);
        sample.write(&format!("capsella/{file}"), &format!("{line}\n{text}"));
        copies.push((file, line));
        if !differs.is_empty() {
            expected.push(format!(
                "exact copy: {differs} of the source differs at {file}:1 "
            ));
        }
    }
    let copies: Vec<_> = copies
        .iter()
        .map(|(file, line)| (*file, line.as_str()))
        .collect();
    sample.list(&copies);
    sample.commit("capsella");
    let expected: Vec<_> = expected.iter().map(String::as_str).collect();
    sample.fails(&expected);
}

/// A file may be moved in the commit that brings a copy into it, and one with a
/// provenance line may go away.
#[test]
fn moved_and_deleted_files_are_no_obstacle() {
    let sample = Sample::new("moved");
    let first = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let line = sample.line("clatra crates/core/src/cbor.rs#L7-L7");
    let new = "crates/format/tests/new.rs";
    let own: String = (0..40)
        .map(|n| format!("const N{n}: u8 = {n};\n"))
        .collect();
    sample.write("capsella/crates/format/tests/old.rs", &own);
    sample.commit("capsella");
    sample.remove("capsella/crates/format/tests/old.rs");
    let text = format!("{own}\n{line}\nfn other() {{}}\n");
    sample.write(&format!("capsella/{new}"), &text);
    sample.list(&[("crates/format/src/cbor.rs", &first), (new, &line)]);
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));

    sample.remove(CBOR);
    sample.list(&[(new, &line)]);
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));
}

/// More lines than the ones that are named would come in unseen.
#[test]
fn copy_ends_where_its_line_says() {
    let sample = Sample::new("goes-on");
    let first = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let file = "crates/format/tests/more.rs";
    for (lines, last) in [("#L1-L4", "L4"), ("#L1-L5", "L5")] {
        let line = sample.line(&format!("clatra crates/core/src/cbor.rs{lines}"));
        sample.write(
            &format!("capsella/{file}"),
            &format!("{line}\n{}", source_text()),
        );
        sample.list(&[("crates/format/src/cbor.rs", &first), (file, &line)]);
        sample.commit("capsella");
        let expected = format!("{file}:1: the copy goes on after {last} at {file}:1 in commit ");
        sample.fails(&[&expected]);
    }

    // Other code may follow, even if it begins alike.
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L4");
    let code: String = CODE.split_inclusive('\n').take(2).collect();
    let text = format!("{line}\n{code}}}\n\nfn mine() {{}}\n");
    sample.write(&format!("capsella/{file}"), &text);
    sample.list(&[("crates/format/src/cbor.rs", &first), (file, &line)]);
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));
}

/// Many files have the same lines around their tests.
#[test]
fn common_lines_are_no_sign_of_a_longer_copy() {
    let sample = Sample::new("common");
    let file = "crates/format/tests/tested.rs";
    let tests = |name: &str| {
        format!(
            "#[cfg(test)]\nmod tests {{\n    use super::*;\n\n    #[test]\n    fn {name}() {{}}\n}}\n"
        )
    };
    let source = format!("{CODE}\n{}", tests("theirs"));
    sample.write("clatra/crates/core/src/tested.rs", &source);
    sample.commit("clatra");
    sample.remove(CBOR);
    let test = "    #[test]\n    fn theirs() {}\n}\n";
    for (lines, text, code) in [
        ("#L1-L3", format!("{CODE}\n{}", tests("mine")), 0),
        ("#L9-L10", test.to_string(), 0),
        ("#L1-L4", source, 1),
    ] {
        let line = sample.line(&format!("clatra crates/core/src/tested.rs{lines}"));
        sample.write(&format!("capsella/{file}"), &format!("{line}\n{text}"));
        sample.list(&[(file, &line)]);
        sample.commit("capsella");
        let (status, errors) = sample.run();
        assert_eq!(status, Some(code), "{lines}: {errors}");
    }
}

/// Without the lines, or the whole hash, nobody can find the source again.
#[test]
fn origin_names_the_lines() {
    let sample = Sample::new("names-lines");
    let good = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let commit = sample.git("clatra", &["rev-parse", "HEAD"]);
    let commit = commit.trim();
    for line in [
        good.replace("#L3-L5", ""),
        good.replace("#L3-L5", "#L5-L3"),
        good.replace("#L3-L5", "#L0-L3"),
        good.replace("#L3-L5", "#L03-L5"),
        good.replace("#L3-L5", "#L3-L+5"),
        good.replace(commit, &commit[..12]),
        good.replace(commit, &commit.to_uppercase()),
        good.replace(commit, "main"),
    ] {
        sample.list(&[("crates/format/src/cbor.rs", &good)]);
        sample.write(CBOR, &format!("{line}\n{CODE}"));
        sample.fails(&["cbor.rs:1: names a source, but not as in AGENTS.md: "]);
        sample.list(&[("crates/format/src/cbor.rs", &line)]);
        sample.fails(&["BORROWED.md: unclear: "]);
    }

    // The source has seven lines.
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L8");
    let rest = source_text().replace("//! Numbers.\n\n", "");
    sample.write(CBOR, &format!("{line}\n{rest}"));
    sample.list(&[("crates/format/src/cbor.rs", &line)]);
    sample.commit("capsella");
    sample.fails(&["cbor.rs:1: cannot be compared with clatra: the file has 7 lines"]);
}

/// A file may hold several pieces, each below its own line, and they may come one
/// after another. The `#!` line and the one about a permission are no code.
#[test]
fn pieces_and_scripts_are_compared() {
    let sample = Sample::new("pieces");
    let script = "#!/bin/sh\nset -eu\necho \"$1\"\n";
    sample.write("clatra/crates/core/run.sh", script);
    sample.write(
        "clatra/crates/cli/src/keys.rs",
        "struct Key;\nstruct Store;\n",
    );
    sample.commit("clatra");

    let first = sample.line("clatra crates/core/src/cbor.rs#L7-L7");
    let second = sample.line("clatra crates/core/src/cbor.rs#L3-L4");
    let key = sample.line("clatra crates/cli/src/keys.rs#L2-L2");
    let note = "// The source says GPL-3.0-only; its owner allowed Apache-2.0, see BORROWED.md.";
    let run = sample
        .line("clatra crates/core/run.sh#L1-L3")
        .replace("//", "#");
    let part = sample
        .line("clatra crates/core/run.sh#L2-L2")
        .replace("//", "#");
    // Each comes in a commit of its own, below what is there already, changed.
    let mut pieces = String::new();
    let code: Vec<&str> = CODE.split_inclusive('\n').collect();
    for (line, code) in [
        (&first, "fn other() {}\n".to_string()),
        (&second, code[..2].concat()),
        (&key, format!("{note}\nstruct Store;\n")),
    ] {
        pieces = format!("{}{line}\n{code}", pieces.replace("other", "changed"));
        sample.write(CBOR, &pieces);
        sample.commit("capsella");
    }
    let (start, rest) = script.split_once('\n').expect("one line");
    sample.write("capsella/run.sh", &format!("{start}\n{run}\n{rest}"));
    sample.write(
        "capsella/part.sh",
        &format!("#!/bin/bash\n{part}\nset -eu\n"),
    );
    let pieces = [first, second, key].join("\n");
    let copies = [
        ("crates/format/src/cbor.rs", &pieces),
        ("part.sh", &part),
        ("run.sh", &run),
    ];
    sample.list(&copies.map(|(file, lines)| (file, lines.as_str())));
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));

    // Nothing has to lead to a script, not even in later commits.
    sample.write("capsella/later.sh", "");
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));

    // The first line of the script is compared too.
    let again = run.replace("run.sh#L1-L3", "run.sh#L1-L2");
    sample.write("capsella/run.sh", &format!("#!/bin/bash\n{again}\n{rest}"));
    sample.commit("capsella");
    sample.fails(&["run.sh:2: not an exact copy: L1 of the source differs at run.sh:2 "]);
}

/// No answer must never look like a good one.
#[test]
fn comparison_that_cannot_be_made_fails() {
    let sample = Sample::new("cannot");
    let line = sample.line("clatra crates/core/src/cbor.rs#L7-L7");
    let old = sample.read(CBOR);
    let more = format!("{old}\n{line}\nfn other() {{}}\n");
    sample.write(CBOR, &more);
    sample.list(&[(
        "crates/format/src/cbor.rs",
        &format!("{}\n{line}", &old[..old.find('\n').unwrap()]),
    )]);
    sample.fails(&["cbor.rs:6: cannot be compared: no commit brings this line"]);
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));

    let rename = |from: &str, to: &str| {
        fs::rename(sample.0.join(from), sample.0.join(to)).expect("cannot rename");
    };
    rename("clatra", "elsewhere");
    let advice = "clone it beside this repository, or run `git fetch` there";
    let first = "cbor.rs:1: cannot be compared with clatra: ";
    sample.fails(&[first, "cbor.rs:6: cannot", advice]);
    // A clone that is behind.
    sample.write("clatra/README.md", "");
    sample.commit("clatra");
    sample.fails(&[first, advice]);
    fs::remove_dir_all(sample.0.join("clatra")).expect("cannot remove");
    rename("elsewhere", "clatra");

    // The oldest commit of a cut history seems to bring everything.
    rename("capsella", "whole");
    let url = format!("file://{}", sample.0.join("whole").display());
    sample.git("", &["clone", "--quiet", "--depth=1", &url, "capsella"]);
    sample.fails(&["borrowed: the history is cut off"]);
}

/// Settings and replacements that a developer may have change nothing.
#[test]
fn settings_of_git_do_not_matter() {
    let sample = Sample::new("settings");
    sample.write("attributes", "*.rs -diff\n");
    let attributes = sample.0.join("attributes").display().to_string();
    for (name, value) in [
        ("core.attributesFile", attributes.as_str()),
        ("diff.orderFile", "/nonexistent"),
        ("log.showRoot", "false"),
        ("log.showSignature", "true"),
        ("log.diffMerges", "separate"),
        ("diff.renames", "copies"),
        ("color.ui", "always"),
    ] {
        sample.git("capsella", &["config", name, value]);
    }
    assert_eq!(sample.run(), (Some(0), String::new()));

    sample.write("clatra/other.rs", "other\n");
    let other = sample.git("clatra", &["hash-object", "-w", "other.rs"]);
    let blob = sample.git("clatra", &["rev-parse", "HEAD:crates/core/src/cbor.rs"]);
    sample.git("clatra", &["replace", blob.trim(), other.trim()]);
    assert_eq!(sample.run(), (Some(0), String::new()));
}

/// A copy may lack its `mod` line in the commit that brings it, because it often
/// does not build before it is changed. After that it must be compiled.
#[test]
fn copy_is_connected() {
    let sample = Sample::new("connected");
    let line = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let lib = "capsella/crates/format/src/lib.rs";
    sample.git("capsella", &["reset", "--quiet", "--hard", "HEAD~1"]);
    let output = sample.output();
    assert_eq!(output.status.code(), Some(0));
    let notes = String::from_utf8_lossy(&output.stdout);
    let expected =
        "crates/format/src/cbor.rs is in no crate yet: the next commit must add its `mod`";
    assert!(notes.contains(expected), "{notes}");

    let missing = "crates/format/src/cbor.rs: borrowed, but in no crate: no `mod` leads to it";
    for text in [
        "",
        "// mod cbor;\n/* mod cbor; */\nconst A: &str = \"mod cbor;\";\n",
        "mod cborg;\nmod cbor { }\nuse cbor;\n",
        "mod inner { mod cbor; }\n",
        "mod other;\n",
    ] {
        sample.write(lib, &format!("{text}// Changed.\n"));
        sample.commit("capsella");
        sample.fails(&[missing]);
    }
    sample.write(lib, "/// Numbers.\n#[cfg(unix)]\npub(crate) mod cbor;\n");
    assert_eq!(sample.run(), (Some(0), String::new()));

    // Files in other places, and the text of the file that has to lead there.
    let copy = format!("{line}\n{CODE}");
    for (file, from, text, connected) in [
        ("src/cbor/new.rs", "src/cbor.rs", "mod new;", true),
        ("src/new.rs", "src/cbor.rs", "mod new;", false),
        ("src/journal/mod.rs", "src/lib.rs", "mod journal;", true),
        ("src/journal/a.rs", "src/journal/mod.rs", "mod a;", true),
        ("src/lost/a.rs", "src/lost.rs", "mod a;", false),
        ("tests/a.rs", "src/lib.rs", "", true),
        ("tests/common/mod.rs", "tests/a.rs", "mod common;", true),
        ("tests/common/b.rs", "tests/a.rs", "mod b;", false),
        ("src/bin/a.rs", "src/lib.rs", "", true),
        ("src/bin/b/main.rs", "src/lib.rs", "", true),
        ("build.rs", "src/lib.rs", "", true),
        ("a.rs", "src/lib.rs", "mod a;", false),
    ] {
        let folder = "capsella/crates/format";
        sample.write(&format!("{folder}/{file}"), &copy);
        let from = format!("{folder}/{from}");
        let old = fs::read_to_string(sample.0.join(&from)).unwrap_or_default();
        sample.write(&from, &format!("{old}\n{text}\n"));
        sample.commit("capsella");
        let (_, errors) = sample.run();
        let reported = errors.contains(&format!("format/{file}: borrowed, but in no crate"));
        assert_eq!(reported, !connected, "{file}: {errors}");
    }
}

#[test]
fn notice_comes_with_the_code() {
    let sample = Sample::new("notice");
    let notice = "Hikae\nCopyright 2026 Hikae contributors\n";
    sample.write("hikae/NOTICE", notice);
    sample.write("hikae/crates/wire/src/limits.rs", "const A: u8 = 1;\n");
    sample.commit("hikae");
    let old = sample.line("clatra crates/core/src/cbor.rs#L3-L5");
    let line = sample.line("hikae crates/wire/src/limits.rs#L1-L1");
    let file = "crates/format/build.rs";
    sample.write(
        &format!("capsella/{file}"),
        &format!("{line}\nconst A: u8 = 1;\n"),
    );
    sample.list(&[("crates/format/src/cbor.rs", &old), (file, &line)]);
    sample.commit("capsella");
    let missing = "build.rs:1: `NOTICE` lacks the text of the one in hikae";
    sample.fails(&[missing]);

    sample.write("capsella/NOTICE", "Hikae\nCopyright Hikae contributors\n");
    sample.commit("capsella");
    sample.fails(&[missing]);

    sample.write("capsella/NOTICE", &format!("Capsella\n\n{notice}"));
    sample.commit("capsella");
    assert_eq!(sample.run(), (Some(0), String::new()));
}
