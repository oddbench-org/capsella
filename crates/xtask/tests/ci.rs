//! The workflows, read line by line: no YAML parser is among the dependencies.

use std::path::Path;
use std::process::Command;

use capsella_xtask::inventory::folders;

/// Only the job `ci` is a required check, so it has to wait for all the others.
#[test]
fn final_job_needs_every_other_job() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let text = std::fs::read_to_string(path).expect("cannot read ci.yml");
    let lines = text.lines().skip_while(|line| *line != "jobs:").skip(1);

    // The jobs are the keys two spaces in.
    let mut others: Vec<&str> = lines
        .clone()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|key| !key.starts_with([' ', '#']))
        .filter_map(|key| key.split(':').next())
        .filter(|job| *job != "ci")
        .collect();
    others.sort_unstable();
    assert!(!others.is_empty(), "no jobs found");

    let needs = lines
        .skip_while(|line| *line != "  ci:")
        .skip(1)
        .take_while(|line| line.starts_with("    "))
        .find_map(|line| line.strip_prefix("    needs: [")?.strip_suffix(']'))
        .expect("the job `ci` has no `needs: [..]` line");
    let mut needs: Vec<&str> = needs.split(',').map(str::trim).collect();
    needs.sort_unstable();

    assert_eq!(needs, others);
}

/// The tests have neither the sources nor the history that this check needs, so
/// it runs by itself, on this repository as it is.
#[test]
fn copies_are_compared_on_every_merge_request() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join(".github/workflows/ci.yml"));
    let text = text.expect("cannot read ci.yml");
    assert!(text.lines().any(|line| line == "  pull_request:"));
    // It would make a failed job count as a good one.
    assert!(!text.contains("continue-on-error"));

    let (_, job) = text.split_once("\n  borrowed:\n").expect("no job");
    let job = job
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with("    "));
    let job: Vec<&str> = job.map(str::trim).collect();
    for step in ["- run: cargo xtask borrowed", "fetch-depth: 0"] {
        assert!(job.contains(&step), "{step}");
    }
    every_source_is_cloned(&job);
}

/// Windows flushes, renames and locks by other code than the rest, so a check that
/// it compiles is not enough for the disk.
#[test]
fn disk_is_tested_on_windows() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let text = std::fs::read_to_string(path).expect("cannot read ci.yml");
    let (_, job) = text.split_once("\n  windows:\n").expect("no job");
    let mut job = job.lines().take_while(|line| line.starts_with("    "));
    assert!(
        job.clone()
            .any(|line| line == "    runs-on: windows-latest")
    );
    assert!(job.any(|line| line == "      - run: cargo test -p capsella-disk --locked"));
}

/// The job clones every repository that `BORROWED.md` has a commit of.
fn every_source_is_cloned(job: &[&str]) {
    let clones = job
        .iter()
        .find_map(|line| line.strip_prefix("for repository in "));
    let clones = clones.and_then(|line| line.strip_suffix("; do"));
    let clones: Vec<&str> = clones.expect("no clones").split(' ').collect();
    let inventory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../BORROWED.md");
    let inventory = std::fs::read_to_string(inventory).expect("cannot read BORROWED.md");
    for folder in folders(&inventory).unwrap() {
        let project = folder.repository.trim_start_matches("oddbench-org/");
        assert!(clones.contains(&project), "{project} is not cloned");
    }
}

/// What the last step of `sources.yml` asks of GitHub, with this report, when
/// `gh` finds these issues, each as `<number> <state>`, and reads this body.
fn asked(script: &str, report: &str, found: &str, body: &str) -> Vec<String> {
    let thread = std::thread::current().id();
    let name = format!("sources-{}-{thread:?}", std::process::id());
    let folder = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
    std::fs::create_dir_all(&folder).expect("cannot create a folder");
    std::fs::write(folder.join("report.md"), report).expect("cannot write the report");
    // In place of `gh`, which would need a repository on GitHub.
    let gh = "gh() { echo \"$*\" >&2; case \"$1 $2\" in \
              'api '*) [ \"$FOUND\" != down ] && echo \"$FOUND\";; \
              'issue view') [ \"$BODY\" != down ] && echo \"$BODY\";; \
              esac; }";
    let output = Command::new("bash")
        .args(["-e", "-c", &format!("{gh}\n{script}")])
        .env("RUNNER_TEMP", &folder)
        .env("GITHUB_REPOSITORY", "owner/name")
        .env("FOUND", found)
        .env("BODY", body)
        .output()
        .expect("cannot run bash");
    let calls = String::from_utf8(output.stderr).expect("not UTF-8");
    let answered = found != "down" && body != "down";
    assert_eq!(output.status.success(), answered, "{calls}");
    std::fs::remove_dir_all(&folder).expect("cannot remove a folder");
    let calls = calls.replace(&format!("{}/", folder.display()), "");
    let mut calls = calls.lines().map(str::to_string);
    // Strangers can give an issue the same title, but not this author.
    let search = calls.next().unwrap_or_default();
    assert!(search.starts_with("api --paginate repos/owner/name/issues?"));
    // `gh` runs the filter, so its conditions are only read here.
    let title = ".title == \"Changes in the sources of borrowed code\"";
    let filter = format!("select({title} and .pull_request == null)");
    for part in ["state=all", "creator=github-actions%5Bbot%5D", &filter] {
        assert!(search.contains(part), "{search}");
    }
    calls.collect()
}

/// The script of the last step of a workflow.
fn last_script(text: &str) -> String {
    let (_, script) = text.rsplit_once("        run: |\n").expect("no script");
    let lines = script.lines().map(|line| {
        assert!(line.is_empty() || line.starts_with("          "), "{line}");
        line.trim_start()
    });
    lines.collect::<Vec<_>>().join("\n")
}

/// The report of each week goes into one issue.
#[test]
fn report_is_an_issue() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let read = |file: &str| std::fs::read_to_string(root.join(file)).expect("cannot read");
    let text = read(".github/workflows/sources.yml");
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let weekly = "\non:\n  schedule:\n    - cron: '23 5 * * 1'\n";
    assert!(text.contains(weekly));
    assert!(text.contains("\n  workflow_dispatch:\n"));
    assert!(text.contains("\npermissions:\n  contents: read\n  issues: write\n\n"));
    assert_eq!(text.matches("permissions:").count(), 1);
    let ci = read(".github/workflows/ci.yml");
    for action in lines.iter().filter(|line| line.contains("uses:")) {
        assert!(ci.contains(action), "not as in ci.yml: {action}");
    }
    every_source_is_cloned(&lines);
    assert!(lines.contains(&"timeout-minutes: 20"));
    // A step runs only after the ones before it, so a failed report ends the job.
    assert!(!text.contains("continue-on-error") && !text.contains("if:"));
    assert!(lines.contains(&"- run: cargo xtask upstream > \"$RUNNER_TEMP/report.md\""));

    let (before, _) = text.rsplit_once("        run: |\n").expect("no script");
    // The token is for the last step alone: the build does not see it.
    assert_eq!(text.matches("github.token").count(), 1);
    assert!(before.contains("cargo xtask upstream"));
    let script = last_script(&text);
    // No text of a source becomes a part of a command.
    assert!(!script.contains("${{"));

    let title = "Changes in the sources of borrowed code";
    let create = format!("issue create --title {title} --body-file report.md");
    let edit = "issue edit 7 --body-file report.md";
    assert_eq!(asked(&script, "news", "", ""), [create]);
    let view = "issue view 7 --json body --jq .body";
    assert_eq!(asked(&script, "news", "7 open", "news"), [view, edit]);
    // The oldest one, opened again.
    let reopened = ["issue reopen 7", view, edit];
    assert_eq!(
        asked(&script, "news", "12 open\n7 closed", "news"),
        reopened
    );
    let done = asked(&script, "", "7 open", "");
    let closing = "Every change of a borrowed file has a decision in `BORROWED.md`.";
    let closed = [
        format!("issue edit 7 --body {closing}"),
        "issue close 7".into(),
    ];
    assert_eq!(done, closed);
    for found in ["7 closed", ""] {
        assert_eq!(asked(&script, "", found, ""), [""; 0]);
    }
    // Without an answer there may be an issue, so none is opened.
    assert_eq!(asked(&script, "news", "down", ""), [""; 0]);
}

/// A change of the body of an issue tells nobody, a comment does.
#[test]
fn a_new_change_is_told() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/sources.yml");
    let script = last_script(&std::fs::read_to_string(path).expect("cannot read"));
    let view = "issue view 7 --json body --jq .body";
    let comment = "issue comment 7 --body The list has new changes.";
    let edit = "issue edit 7 --body-file report.md";
    // A subject is data: as a pattern of `grep`, this bracket would be an error.
    let report = "Changes:\n\n    a1 [one\n    b2 two\n";

    let grown = asked(&script, report, "7 open", "Changes:\n\n    a1 [one");
    assert_eq!(grown, [view, comment, edit]);
    // The same list, with the line ends that GitHub can give back.
    let same = asked(&script, report, "7 open", &report.replace('\n', "\r\n"));
    assert_eq!(same, [view, edit]);
    let shorter = asked(&script, "Changes:\n\n    b2 two\n", "7 open", report);
    assert_eq!(shorter, [view, edit]);
    // A closed issue can hold the closing text.
    let closing = "Every change of a borrowed file has a decision in `BORROWED.md`.";
    let again = asked(&script, report, "7 closed", closing);
    assert_eq!(again, ["issue reopen 7", view, comment, edit]);
    // Without the old list nothing is written over it.
    assert_eq!(asked(&script, report, "7 open", "down"), [view]);
}
