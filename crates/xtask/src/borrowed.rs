//! Files with borrowed code are listed in `BORROWED.md`.
//!
//! A provenance line is a comment of its own above the code; `AGENTS.md` shows
//! the form. A file counts after `git add`.
//!
//! What the command cannot see:
//! - borrowed code without a provenance line. A comment that looks like one is
//!   reported, unless it only names a project, links to it or gives a short hash
//!   without the name of the organisation;
//! - a provenance line in a Markdown file;
//! - in a file that is not Rust, a comment that begins with anything but `#`, `//`,
//!   `/*` or `<!--`, and that one of these belongs to a string: it counts;
//! - lists of words and passwords: `tests/inventory.rs` checks them.
//!
//! Not checked yet: what `BORROWED.md` lists although it is not here, the license,
//! whether the code equals the lines that are named, whether a crate uses it, and
//! the `NOTICE` of the source.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use crate::inventory::{copies, names_source, origin};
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

/// Every broken rule; an error means that something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let inventory = read(root, "BORROWED.md")?;
    let listed = copies(&inventory)?;
    let mut problems = Vec::new();
    for file in tracked(root)?.iter().filter(|file| !markdown(file)) {
        let bytes = fs::read(root.join(file));
        let bytes = bytes.map_err(|error| format!("cannot read {file}: {error}"))?;
        for (number, line) in comments(file, &String::from_utf8_lossy(&bytes))? {
            if origin(line).is_none() {
                if names_source(line) {
                    problems.push(format!(
                        "{file}:{number}: names a source, but not as in AGENTS.md: {line}"
                    ));
                }
                continue;
            }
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
