//! Files with borrowed code are listed in `BORROWED.md`.
//!
//! A provenance line is a comment of its own above the code; `AGENTS.md` shows
//! the form. A file counts after `git add`.
//!
//! What the command cannot see:
//! - borrowed code without a provenance line, or with one of another form;
//! - a provenance line in a Markdown file;
//! - that a line belongs to a string, in a file that is not Rust: it counts;
//! - lists of words and passwords: `tests/inventory.rs` checks them.
//!
//! Not checked yet: what `BORROWED.md` lists although it is not here, the license,
//! whether the code equals the lines that are named, whether a crate uses it, and
//! the `NOTICE` of the source.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use crate::inventory::{copies, origin};
use crate::links::{markdown, read, tracked};
use crate::scenarios::split;

/// The provenance lines of a file, each with its number.
fn origins<'a>(file: &str, text: &'a str) -> Result<Vec<(usize, &'a str)>, String> {
    let lines = text.lines().enumerate();
    let mut lines: Vec<(usize, &str)> = lines.map(|(at, line)| (at + 1, line)).collect();
    if file.ends_with(".rs") {
        // Only what is in a comment counts.
        let (_, comments) =
            split(text).ok_or_else(|| format!("{file}: unfinished literal or comment"))?;
        lines = Vec::new();
        for (at, comment) in comments {
            let first = text[..at].matches('\n').count() + 1;
            let comment = comment.lines().enumerate();
            lines.extend(comment.map(|(at, line)| (first + at, line)));
        }
    }
    let lines = lines
        .into_iter()
        .map(|(number, line)| (number, line.trim()));
    Ok(lines.filter(|(_, line)| origin(line).is_some()).collect())
}

/// Every broken rule; an error means that something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let inventory = read(root, "BORROWED.md")?;
    let listed = copies(&inventory)?;
    let mut problems = Vec::new();
    for file in tracked(root)?.iter().filter(|file| !markdown(file)) {
        let bytes = fs::read(root.join(file));
        let bytes = bytes.map_err(|error| format!("cannot read {file}: {error}"))?;
        for (number, line) in origins(file, &String::from_utf8_lossy(&bytes))? {
            if !listed.contains(&(file.as_str(), line)) {
                problems.push(format!("{file}:{number}: not in BORROWED.md: {line}"));
            }
        }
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
