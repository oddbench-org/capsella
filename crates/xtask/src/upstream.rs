//! What changed in the sources since the commits recorded in `BORROWED.md`, in
//! the files whose code is copied here or which `Decisions` says to take, and has
//! no item under `Upstream changes` yet.
//!
//! The report is Markdown on standard output, and nothing there means that
//! nothing is left to decide. A source is read from its clone beside this
//! repository, up to its main branch. The whole of a file counts, not only the
//! recorded lines.
//!
//! Known limits:
//! - nothing is fetched: a clone shows what it had at the last fetch, so the
//!   commit looked up to is named on standard error;
//! - a file that moves is listed as gone, and what happens under its new name is
//!   not seen until `BORROWED.md` records that name;
//! - new files of a source, its `NOTICE` and what stands under `Lists` in
//!   `BORROWED.md` are not followed;
//! - after a source renames its default branch, `git fetch` can leave
//!   `origin/HEAD` on the old one, and what is new is missed until
//!   `git remote set-head origin --auto`;
//! - a merge can be listed beside the commits that it brings;
//! - a commit subject that is not UTF-8 stops the command.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use crate::inventory::{copies, decisions, origin, upstream};
use crate::links::{git, read};

/// The main branch of a clone, as its source names it.
const MAIN: &str = "refs/remotes/origin/HEAD";

/// The files of one source that Capsella depends on, each with a commit recorded
/// for it.
type Files<'a> = BTreeSet<(&'a str, &'a str)>;

/// Commits of one source that change such files, the oldest first: the time and
/// hash of each, then its subject and the files.
type Changes = BTreeMap<(u64, String), (String, BTreeSet<String>)>;

/// The files by source: what is copied here, and what `Decisions` says to take.
fn borrowed(inventory: &str) -> Result<BTreeMap<&str, Files<'_>>, String> {
    let copied = copies(inventory)?.into_iter();
    let copied = copied.filter_map(|(_, line)| origin(line));
    let decided = decisions(inventory)?.into_iter();
    let taken = decided.filter(|item| item.decision != "anew");
    let mut sources: BTreeMap<&str, Files> = BTreeMap::new();
    for source in copied.chain(taken.map(|item| item.source)) {
        let project = source.repository.trim_start_matches("oddbench-org/");
        let files = sources.entry(project).or_default();
        files.insert((source.path, source.commit));
    }
    Ok(sources)
}

/// The clone of a source beside this repository, if it has the whole history and
/// says which branch is the main one.
fn clone_of(root: &Path, project: &str) -> Result<PathBuf, String> {
    let clone = root.join("..").join(project);
    if !clone.join(".git").exists() {
        return Err(format!(
            "no clone of {project} beside this repository: run \
             `git clone https://github.com/oddbench-org/{project}` there"
        ));
    }
    if git(&clone, &["rev-parse", "--is-shallow-repository"])?.trim() != "false" {
        return Err(format!(
            "the history of ../{project} is cut off, run `git fetch --unshallow` there"
        ));
    }
    let main = git(&clone, &["rev-parse", "--verify", MAIN]);
    main.map_err(|error| {
        format!("{error}: run `git remote set-head origin --auto` in ../{project}")
    })?;
    Ok(clone)
}

/// Whether git can list the changes of the file: it would list nothing for a path
/// that was not there, or for a main branch without the recorded commit.
fn comparable(clone: &Path, project: &str, path: &str, since: &str) -> Result<(), String> {
    let fail = |what| {
        format!("the recorded commit {since} of {project} {what}: run `git fetch` in ../{project}")
    };
    git(clone, &["cat-file", "-e", &format!("{since}^{{commit}}")])
        .map_err(|_| fail("is not there"))?;
    git(clone, &["merge-base", "--is-ancestor", since, MAIN])
        .map_err(|_| fail("is not in the main branch"))?;
    let kind = git(clone, &["cat-file", "-t", &format!("{since}:{path}")]);
    if kind.is_ok_and(|kind| kind == "blob\n") {
        return Ok(());
    }
    Err(format!(
        "{project} has no file `{path}` at {since}: correct BORROWED.md"
    ))
}

fn changes(clone: &Path, project: &str, files: &Files) -> Result<Changes, String> {
    let mut changes = Changes::new();
    for (path, since) in files {
        comparable(clone, project, path, since)?;
        let range = format!("{since}..{MAIN}");
        let file = format!(":(literal){path}");
        // The full history: a merge can throw a change away. A setting can make git
        // follow a file, and then it leaves merges out.
        let mut log = vec!["log", "-z", "--no-follow", "--full-history"];
        log.extend([
            "--no-show-signature",
            "--format=%ct %H %s",
            &range,
            "--",
            &file,
        ]);
        for commit in git(clone, &log)?.split_terminator('\0') {
            let mut parts = commit.splitn(3, ' ');
            let mut part = || parts.next().unwrap_or_default();
            let (time, hash, subject) = (part(), part(), part());
            let key = (time.parse().unwrap_or_default(), hash.to_string());
            let change = changes.entry(key);
            let change = change.or_insert_with(|| (subject.to_string(), BTreeSet::new()));
            change.1.insert(path.to_string());
        }
    }
    Ok(changes)
}

/// A line of the report, in a code block: there GitHub tells nobody that a name
/// stands there and applies no markup. A carriage return would end the block.
fn code(text: &str) -> String {
    format!("    {}\n", text.replace(char::is_control, " "))
}

fn report(root: &Path) -> Result<String, String> {
    let inventory = read(root, "BORROWED.md")?;
    let decided = upstream(&inventory)?;
    let mut report = String::new();
    for (project, files) in borrowed(&inventory)? {
        let clone = clone_of(root, project)?;
        let tip = git(
            &clone,
            &[
                "log",
                "-1",
                "--no-show-signature",
                "--format=%H of %cs",
                MAIN,
            ],
        )?;
        eprintln!("upstream: {project}: looked up to {}", tip.trim());
        let mut changes = changes(&clone, project, &files)?;
        changes.retain(|(_, commit), (_, paths)| {
            paths.retain(|path| !decided.contains(&(commit.as_str(), path.as_str())));
            !paths.is_empty()
        });
        if changes.is_empty() {
            continue;
        }
        report += &format!("\n## oddbench-org/{project}\n\n");
        for ((_, commit), (subject, paths)) in changes {
            report += &code(&format!("{commit} {subject}"));
            for path in paths {
                let now = git(&clone, &["cat-file", "-e", &format!("{MAIN}:{path}")]);
                let moved = " (gone: if it moved, record its new place under Decisions, \
                             at the first commit that has it)";
                let gone = if now.is_ok() { "" } else { moved };
                report += &code(&format!("  {path}{gone}"));
            }
        }
    }
    if !report.is_empty() {
        report.insert_str(
            0,
            "These commits change borrowed code, and `BORROWED.md` has no decision about\n\
             them under `Upstream changes`.\n",
        );
    }
    Ok(report)
}

/// Runs the command on this repository, or on the tree given as the argument.
pub fn run(args: Vec<OsString>) -> ExitCode {
    let root = match args.as_slice() {
        [] => Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")),
        [root] => Path::new(root),
        _ => {
            eprintln!("usage: cargo xtask upstream [<root>]");
            return ExitCode::from(2);
        }
    };
    match report(root) {
        Ok(report) => {
            print!("{report}");
            ExitCode::SUCCESS
        }
        Err(message) => {
            eprintln!("upstream: {message}");
            ExitCode::FAILURE
        }
    }
}
