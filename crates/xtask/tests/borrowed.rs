//! `cargo xtask borrowed`, checked through the built binary on repositories
//! made for each test.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Stdio};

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
        let commit = self.git("clatra", &["rev-parse", "HEAD"]);
        let commit = commit.trim();
        let text = format!(
            "# Borrowed code\n\n## In this repository\n\n{copies}\
             ## Permissions\n\n## Sources\n\n\
             ### `oddbench-org/clatra` at `{commit}`\n\n\
             | `crates/core` | Apache-2.0 | 1 | 0 | 0 |\n\n\
             ## Decisions\n\nEach item is a decision.\n\n### 1. Sample\n"
        );
        self.write("capsella/BORROWED.md", &text);
    }

    /// Runs the command; returns its exit code and stderr.
    fn run(&self) -> (Option<i32>, String) {
        let output = command(env!("CARGO_BIN_EXE_capsella-xtask"))
            .arg("borrowed")
            .arg(self.0.join("capsella"))
            .output()
            .expect("cannot run xtask");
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
