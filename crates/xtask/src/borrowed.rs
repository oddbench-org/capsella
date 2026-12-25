//! Files with borrowed code are listed in `BORROWED.md`, no others are, and the
//! license of the source allows the code to be there.
//!
//! A provenance line is a comment of its own above the code; `AGENTS.md` shows
//! the form. A file counts after `git add`.
//!
//! What the command cannot see:
//! - borrowed code without a provenance line. A comment that looks like one is
//!   reported, unless it only names a project, links to it or gives a short hash
//!   without the name of the organisation;
//! - that `Decisions` says nothing about a copy;
//! - a provenance line in a Markdown file;
//! - in a file that is not Rust, a comment that begins with anything but `#`, `//`,
//!   `/*` or `<!--`, and that one of these belongs to a string: it counts;
//! - that a library brings in a file of a program with `#[path]`;
//! - lists of words and passwords: `tests/inventory.rs` checks them.
//!
//! Not checked yet: whether the code equals the lines that are named, whether a
//! crate uses it, and the `NOTICE` of the source.

use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use crate::inventory::{copies, decisions, folder_of, folders, names_source, origin, permitted};
use crate::licenses::{APACHE, GPL, GPL_CRATES};
use crate::links::{markdown, read, tracked};
use crate::scenarios::split;

/// What begins a comment in a file that is not Rust, at the start of a word.
const SIGNS: [&str; 4] = ["#", "//", "/*", "<!--"];

/// The comments of a file, line by line, each with its number.
fn comments<'a>(file: &str, text: &'a str) -> Result<Vec<(usize, &'a str)>, String> {
    if !file.ends_with(".rs") {
        let comment = |line: &'a str| {
            let mut words = line.char_indices().filter(|(at, _)| {
                let before = line[..*at].chars().next_back();
                before.is_none_or(char::is_whitespace)
            });
            let at = words.find(|(at, _)| SIGNS.iter().any(|sign| line[*at..].starts_with(sign)));
            at.map(|(at, _)| line[at..].trim_end())
        };
        let lines = text.lines().enumerate();
        return Ok(lines
            .filter_map(|(at, line)| Some((at + 1, comment(line)?)))
            .collect());
    }
    let (_, comments) =
        split(text).ok_or_else(|| format!("{file}: unfinished literal or comment"))?;
    let lines = comments.into_iter().flat_map(|(at, comment)| {
        let first = text[..at].matches('\n').count() + 1;
        let lines = comment.lines().enumerate();
        lines.map(move |(at, line)| (first + at, line.trim()))
    });
    Ok(lines.collect())
}

/// The line below a provenance line whose license the owner of the file allowed.
const PERMITTED: &str =
    "The source says GPL-3.0-only; its owner allowed Apache-2.0, see BORROWED.md.";

/// Whether code from a folder under the license `from` may stand in the file or
/// folder `to` under the license `says`.
pub fn may_enter(to: &str, says: &str, from: &str, permitted: bool) -> bool {
    let program = |name: &&str| to.starts_with(&(name.replace("capsella-", "crates/") + "/"));
    match (says, from) {
        (APACHE, APACHE) => true,
        (APACHE, GPL) => permitted,
        (GPL, GPL) => GPL_CRATES.iter().any(program),
        _ => false,
    }
}

/// Every broken rule; an error means that something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let inventory = read(root, "BORROWED.md")?;
    decisions(&inventory)?;
    let listed = copies(&inventory)?;
    let folders = folders(&inventory)?;
    let files = tracked(root)?;
    let mut texts = Vec::new();
    for file in files.iter().filter(|file| !markdown(file)) {
        let bytes = fs::read(root.join(file));
        let bytes = bytes.map_err(|error| format!("cannot read {file}: {error}"))?;
        texts.push((file.as_str(), String::from_utf8_lossy(&bytes).into_owned()));
    }
    let mut problems = Vec::new();
    let mut here = BTreeSet::new();
    for (file, text) in &texts {
        for (number, line) in comments(file, text)? {
            let place = format!("{file}:{number}");
            let Some(source) = origin(line) else {
                if names_source(line) {
                    problems.push(format!(
                        "{place}: names a source, but not as in AGENTS.md: {line}"
                    ));
                }
                continue;
            };
            here.insert((*file, line));
            if !listed.contains(&(*file, line)) {
                problems.push(format!("{place}: not in BORROWED.md: {line}"));
            }
            let folder = folder_of(&folders, &source);
            let from = folder.map_or("not in `Sources`", |folder| folder.license);
            let permitted = permitted(&inventory, &source)?;
            if !may_enter(file, source.license, from, permitted) {
                problems.push(format!(
                    "{place}: the license of the source is {from}, so the code cannot be here as {}",
                    source.license
                ));
            }
            let next = text.lines().nth(number).unwrap_or_default();
            if source.license != from && permitted && !next.ends_with(PERMITTED) {
                problems.push(format!("{place}: the next line must be `{PERMITTED}`"));
            }
        }
    }
    for (file, line) in listed.difference(&here) {
        problems.push(format!("BORROWED.md: `{file}` has no line {line}"));
    }
    Ok(problems)
}

/// Runs the command on this repository, or on the tree given as the argument.
pub fn run(args: Vec<OsString>) -> ExitCode {
    let root = match args.as_slice() {
        [] => Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")),
        [root] => Path::new(root),
        _ => {
            eprintln!("usage: cargo xtask borrowed [<root>]");
            return ExitCode::from(2);
        }
    };
    match check(root) {
        Ok(problems) if problems.is_empty() => ExitCode::SUCCESS,
        Ok(problems) => {
            eprintln!("borrowed: check failed:\n  {}", problems.join("\n  "));
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("borrowed: {message}");
            ExitCode::FAILURE
        }
    }
}
