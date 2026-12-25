//! What changed in the sources since the commits recorded in `BORROWED.md`, in
//! the files whose code is copied here or which `Decisions` says to take.
//!
//! The report is Markdown on standard output, and nothing there means that
//! nothing changed. A source is read from its clone beside this repository, up
//! to its main branch.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::path::Path;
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

fn changes(clone: &Path, files: &Files) -> Result<Changes, String> {
    let mut changes = Changes::new();
    for (path, since) in files {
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

fn report(root: &Path) -> Result<String, String> {
    let inventory = read(root, "BORROWED.md")?;
    let decided = upstream(&inventory)?;
    let mut report = String::new();
    for (project, files) in borrowed(&inventory)? {
        let mut changes = changes(&root.join("..").join(project), &files)?;
        changes.retain(|(_, commit), (_, paths)| {
            paths.retain(|path| !decided.contains(&(commit.as_str(), path.as_str())));
            !paths.is_empty()
        });
        if changes.is_empty() {
            continue;
        }
        report += &format!("\n## oddbench-org/{project}\n\n");
        for ((_, commit), (subject, paths)) in changes {
            report += &format!("    {commit} {subject}\n");
            for path in paths {
                report += &format!("      {path}\n");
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
