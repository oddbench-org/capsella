//! `cargo xtask upstream`, checked through the built binary on repositories made
//! for each test.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::process::Output;

use common::{Sample, command};

/// The repository that the clone `clatra` beside `capsella` comes from.
const ORIGIN: &str = "clatra-origin";

const COPIED: &str = "crates/core/src/cbor.rs";
const TAKEN: &str = "crates/core/src/aead.rs";
const READ_ONLY: &str = "crates/core/src/keys.rs";

impl Sample {
    /// A source with one commit and its clone. Lines of `COPIED` are here,
    /// `TAKEN` is to be taken, and `READ_ONLY` was only read.
    fn upstream(name: &str) -> Sample {
        let sample = Sample::empty(&format!("upstream-{name}"));
        for file in [COPIED, TAKEN, READ_ONLY] {
            sample.write(&format!("{ORIGIN}/{file}"), "one\ntwo\nthree\n");
        }
        sample.commit(ORIGIN);
        sample.git("", &["clone", "--quiet", ORIGIN, "clatra"]);
        sample.borrow(&sample.head());
        sample
    }

    /// Writes `BORROWED.md` with this commit recorded for each file.
    fn borrow(&self, since: &str) {
        let source =
            |file: &str| format!("oddbench-org/clatra {file}#L1-L2 at {since}, Apache-2.0");
        let text = format!(
            "# Borrowed code\n\n## In this repository\n\n\
             - `crates/format/src/cbor.rs`: a sample.\n\n  `// From {}.`\n\n\
             ## Decisions\n\n### 1. Sample\n\n\
             - with changes, for `crypto`: `{}`\n  A sample.\n\
             - anew, for `crypto`: `{}`\n  A sample.\n",
            source(COPIED),
            source(TAKEN),
            source(READ_ONLY),
        ) + "\n## Upstream changes\n\n";
        self.write("capsella/BORROWED.md", &text);
    }

    fn head(&self) -> String {
        self.git(ORIGIN, &["rev-parse", "HEAD"]).trim().to_string()
    }

    /// Commits what was done in the source, fetches it into the clone and
    /// returns its hash.
    fn publish(&self, subject: &str) -> String {
        self.git(ORIGIN, &["add", "--all"]);
        self.git(ORIGIN, &["commit", "--quiet", "--message", subject]);
        self.git("clatra", &["fetch", "--quiet"]);
        self.head()
    }

    fn change(&self, files: &[&str], subject: &str) -> String {
        for file in files {
            self.write(&format!("{ORIGIN}/{file}"), &format!("{subject}\n"));
        }
        self.publish(subject)
    }

    fn output(&self) -> Output {
        command(env!("CARGO_BIN_EXE_capsella-xtask"))
            .arg("upstream")
            .arg(self.0.join("capsella"))
            .output()
            .expect("cannot run xtask")
    }

    /// Adds these items under `Upstream changes`.
    fn decide(&self, items: &str) {
        let file = self.0.join("capsella/BORROWED.md");
        let text = fs::read_to_string(file).expect("cannot read BORROWED.md");
        self.write("capsella/BORROWED.md", &(text + items));
    }

    /// Each commit of the report with each file under it.
    fn listed(&self) -> BTreeSet<(String, String)> {
        let mut commit = String::new();
        let mut listed = BTreeSet::new();
        for line in self.report().lines() {
            if let Some(file) = line.strip_prefix("      ") {
                listed.insert((commit.clone(), file.to_string()));
            } else if let Some(change) = line.strip_prefix("    ") {
                commit = change.split(' ').next().unwrap_or_default().to_string();
            }
        }
        listed
    }

    /// The report of a run that must succeed.
    fn report(&self) -> String {
        let output = self.output();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(0), "{errors}");
        String::from_utf8(output.stdout).expect("not UTF-8")
    }
}

#[test]
fn lists_only_borrowed_paths() {
    let sample = Sample::upstream("borrowed-paths");
    assert_eq!(sample.report(), "");

    let other = sample.change(&[READ_ONLY, "README.md"], "Change what was only read");
    assert_eq!(sample.report(), "");

    let borrowed = sample.change(&[COPIED, TAKEN], "Change what is borrowed");
    let report = sample.report();
    let listed = format!(
        "\n## oddbench-org/clatra\n\n    {borrowed} Change what is borrowed\n      \
         {TAKEN}\n      {COPIED}\n"
    );
    assert!(report.ends_with(&listed), "{report}");
    assert!(!report.contains(&other), "{report}");
}

#[test]
fn every_change_has_a_decision() {
    let sample = Sample::upstream("decision");
    let first = sample.change(&[COPIED, TAKEN], "First");
    let second = sample.change(&[COPIED], "Second");
    let pair = |commit: &String, file: &str| (commit.clone(), file.to_string());
    let [a, b, c] = [(&first, TAKEN), (&first, COPIED), (&second, COPIED)];
    let [a, b, c] = [a, b, c].map(|(commit, file)| pair(commit, file));
    let listed = |pairs: &[&(String, String)]| pairs.iter().copied().cloned().collect();
    let found: BTreeSet<_> = sample.listed();
    assert_eq!(found, listed(&[&a, &b, &c]));

    // A decision covers its commit and its files, and nothing else.
    sample.decide(&format!(
        "- not needed, `{first}`: `{COPIED}`\n  A reason.\n"
    ));
    assert_eq!(sample.listed(), listed(&[&a, &c]));

    sample.decide(&format!(
        "- carried over, `{first}`: `{TAKEN}`\n  A reason.\n\n\
         - carried over, `{second}`: `{TAKEN}`, `{COPIED}`\n  A reason\n  on two lines.\n"
    ));
    assert_eq!(sample.report(), "");
}

#[test]
fn a_decision_that_cannot_be_read_fails() {
    let sample = Sample::upstream("unreadable");
    let commit = sample.change(&[COPIED], "Change");
    let item = format!("- not needed, `{commit}`: `{COPIED}`");
    let records = sample.0.join("capsella/BORROWED.md");
    let records = fs::read_to_string(records).expect("cannot read BORROWED.md");
    let unclear = "BORROWED.md: unclear: ";
    let bare = "BORROWED.md: no reason: ";
    for (items, message) in [
        (format!("{item}\n"), bare),
        (format!("{item}\n\n{item}\n  A reason.\n"), bare),
        (format!("{item}\n  \n"), bare),
        (format!("{item}: in the line\n  A reason.\n"), unclear),
        (
            item.replace("not needed", "later") + "\n  A reason.\n",
            unclear,
        ),
        (item.replace("- ", "* ") + "\n  A reason.\n", unclear),
        (
            item.replace(&commit, &commit[..12]) + "\n  A reason.\n",
            unclear,
        ),
        (format!("- not needed, `{commit}`\n  A reason.\n"), unclear),
        (format!("  {item}\n  A reason.\n"), unclear),
        // It would pass as a part of the reason above it.
        (format!("{item}\n  A reason.\n  {item}\n"), unclear),
        ("Some words.\n".to_string(), unclear),
    ] {
        sample.write("capsella/BORROWED.md", &format!("{records}{items}"));
        let output = sample.output();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{items}{errors}");
        assert!(errors.contains(message), "{items}{errors}");
        assert!(output.stdout.is_empty(), "{items}");
    }
}
