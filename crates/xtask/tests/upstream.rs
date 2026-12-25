//! `cargo xtask upstream`, checked through the built binary on repositories made
//! for each test.

mod common;

use std::collections::BTreeSet;
use std::fs;
use std::process::Output;

use common::{Sample, command};
use pulldown_cmark::{Event, Parser, Tag, TagEnd};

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

    /// Asserts that there is no report, but a message that says each of these.
    fn fails(&self, expected: &[&str]) {
        let output = self.output();
        let errors = String::from_utf8_lossy(&output.stderr);
        assert_eq!(output.status.code(), Some(1), "{expected:?}: {errors}");
        assert!(output.stdout.is_empty(), "{expected:?}");
        for expected in expected {
            assert!(errors.contains(expected), "{expected}: {errors}");
        }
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

/// An empty report would say that nothing changed.
#[test]
fn a_history_that_cannot_be_compared_fails() {
    let sample = Sample::upstream("history");
    let first = sample.head();
    sample.borrow(&"0".repeat(64));
    sample.fails(&["is not there: run `git fetch`"]);

    // A commit that the clone has, but not in its main branch.
    sample.git(ORIGIN, &["checkout", "--quiet", "-b", "side"]);
    let side = sample.change(&[COPIED], "On a side branch");
    sample.borrow(&side);
    sample.fails(&["is not in the main branch: run `git fetch`"]);
    sample.git(ORIGIN, &["checkout", "--quiet", "-"]);

    sample.git(ORIGIN, &["rm", "--quiet", TAKEN]);
    sample.borrow(&sample.publish("Remove"));
    sample.fails(&[
        "no file `crates/core/src/aead.rs` at",
        "correct BORROWED.md",
    ]);
    sample.borrow(&first);

    sample.git("clatra", &["remote", "set-head", "origin", "--delete"]);
    sample.fails(&["run `git remote set-head origin --auto`"]);

    // Only an address makes git cut the history of a local clone.
    fs::remove_dir_all(sample.0.join("clatra")).expect("cannot remove the clone");
    sample.fails(&["no clone", "https://github.com/oddbench-org/clatra"]);
    let address = format!("file://{}", sample.0.join(ORIGIN).display());
    sample.git("", &["clone", "--quiet", "--depth=1", &address, "clatra"]);
    sample.fails(&["cut off, run `git fetch --unshallow`"]);
}

/// A clone shows what it had at the last fetch, so "nothing" needs a commit.
#[test]
fn an_empty_report_says_how_far_it_looked() {
    let sample = Sample::upstream("how-far");
    let other = sample.change(&[READ_ONLY], "Change what was only read");
    let output = sample.output();
    let errors = String::from_utf8_lossy(&output.stderr);
    let looked = format!("upstream: clatra: looked up to {other} of 20");
    assert!(
        output.stdout.is_empty() && errors.contains(&looked),
        "{errors}"
    );
}

/// The report is a public issue: a name there would be told, and markup would
/// take effect.
#[test]
fn text_of_a_source_takes_no_effect() {
    let sample = Sample::upstream("markup");
    // For GitHub a carriage return ends a line.
    let subject = "Ping @octocat <img src=x> ```\r\r@octocat [a](b)\r# heading";
    let commit = sample.change(&[COPIED], subject);
    let report = sample.report();

    let mut code = String::new();
    let mut in_code = false;
    for event in Parser::new(&report) {
        match event {
            Event::Start(Tag::CodeBlock(_)) => in_code = true,
            Event::End(TagEnd::CodeBlock) => in_code = false,
            Event::Text(text) if in_code => code.push_str(&text),
            event => {
                let outside = format!("{event:?}");
                let found = ["octocat", "img", "Html", "Link"];
                let found = found.iter().any(|word| outside.contains(word));
                assert!(!found, "{outside}: {report:?}");
            }
        }
    }
    let line = format!("{commit} {}\n  {COPIED}\n", subject.replace('\r', " "));
    assert_eq!(code, line, "{report:?}");
}

#[test]
fn a_renamed_or_deleted_file_is_listed_as_gone() {
    let sample = Sample::upstream("gone");
    sample.git(ORIGIN, &["mv", COPIED, "crates/core/src/form.rs"]);
    let renamed = sample.publish("Rename");
    sample.git(ORIGIN, &["rm", "--quiet", TAKEN]);
    let deleted = sample.publish("Delete");

    let report = sample.report();
    for (commit, subject, file) in [(&renamed, "Rename", COPIED), (&deleted, "Delete", TAKEN)] {
        let mark = "(gone: if it moved, record its new place under Decisions, \
                    at the first commit that has it)";
        let listed = format!("    {commit} {subject}\n      {file} {mark}\n");
        assert!(report.contains(&listed), "{report}");
    }

    // The mark is no part of the name in a decision.
    sample.decide(&format!(
        "- carried over, `{renamed}`: `{COPIED}`\n  A reason.\n\
         - not needed, `{deleted}`: `{TAKEN}`\n  A reason.\n"
    ));
    assert_eq!(sample.report(), "");
}

/// The whole file counts, not only the recorded lines, and a change that a merge
/// threw away is still a change.
#[test]
fn a_change_is_listed_wherever_it_is() {
    let sample = Sample::upstream("wherever");
    sample.write(&format!("{ORIGIN}/{TAKEN}"), "one\ntwo\nchanged\n");
    let outside = sample.publish("Below the recorded lines");
    assert!(sample.report().contains(&outside), "{}", sample.report());

    sample.git(ORIGIN, &["branch", "early"]);
    let change = sample.change(&[COPIED], "Change");
    sample.borrow(&change);
    assert_eq!(sample.report(), "");

    // The merge brings back what the recorded commit has changed.
    sample.git(ORIGIN, &["checkout", "--quiet", "early"]);
    sample.write(&format!("{ORIGIN}/{READ_ONLY}"), "aside\n");
    sample.publish("Aside");
    sample.git(ORIGIN, &["checkout", "--quiet", "-"]);
    let merge = ["merge", "--quiet", "--no-commit", "--no-ff", "early"];
    sample.git(ORIGIN, &merge);
    sample.write(&format!("{ORIGIN}/{COPIED}"), "one\ntwo\nthree\n");
    let merged = sample.publish("Merge");

    let listed = format!("    {merged} Merge\n      {COPIED}\n");
    assert!(sample.report().contains(&listed), "{}", sample.report());
    // Where a setting makes git follow a file, it leaves merges out.
    sample.git("clatra", &["config", "log.follow", "true"]);
    assert!(sample.report().contains(&listed), "{}", sample.report());
}

/// Each source is read, and a file from the oldest commit recorded for it.
#[test]
fn every_source_and_every_record_counts() {
    let sample = Sample::upstream("records");
    // `hikae` comes after `clatra`, in which nothing is new.
    let file = "crates/wire/src/limits.rs";
    let change = |text: &str| {
        sample.write(&format!("hikae-origin/{file}"), text);
        sample.commit("hikae-origin");
        let head = sample.git("hikae-origin", &["rev-parse", "HEAD"]);
        head.trim().to_string()
    };
    let old = change("one\n");
    let between = change("two\n");
    let new = change("three\n");
    let after = change("four\n");
    sample.git("", &["clone", "--quiet", "hikae-origin", "hikae"]);

    // A newer record stands above the older one, and another below it.
    let items = [&new, &old, &new].map(|since| {
        let source = format!("oddbench-org/hikae {file}#L1-L1 at {since}, Apache-2.0");
        format!("- with changes, for `format`: `{source}`\n  A sample.\n")
    });
    let records = sample.0.join("capsella/BORROWED.md");
    let records = fs::read_to_string(records).expect("cannot read BORROWED.md");
    let next = "\n## Upstream changes";
    let records = records.replace(next, &(items.concat() + next));
    sample.write("capsella/BORROWED.md", &records);

    let listed = [between, new, after].map(|commit| (commit, file.to_string()));
    assert_eq!(sample.listed(), listed.into_iter().collect());
}
