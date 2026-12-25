//! Every scenario of `docs/scenarios.md` has a test that carries it out.
//!
//! A mark is a comment line of its own, `// scenario: <name>`, above a test.
//! The sources are scanned as text, not parsed as Rust.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

const DOCUMENT: &str = "docs/scenarios.md";

/// The names under the level three headings of the document, with their lines.
fn headings(document: &str) -> impl Iterator<Item = (usize, &str)> {
    document.lines().enumerate().filter_map(|(index, line)| {
        let heading = line.trim_start_matches(' ');
        let rest = heading.strip_prefix("###")?;
        // Four spaces or more make a code block, as in the introduction.
        let is_heading =
            line.len() - heading.len() < 4 && (rest.is_empty() || rest.starts_with([' ', '\t']));
        is_heading.then(|| (index + 1, rest.trim()))
    })
}

/// Whether the name is snake_case and starts with a letter.
fn well_formed(name: &str) -> bool {
    name.starts_with(|first: char| first.is_ascii_lowercase())
        && name.split('_').all(|word| {
            !word.is_empty()
                && word
                    .bytes()
                    .all(|b| b.is_ascii_lowercase() || b.is_ascii_digit())
        })
}

fn ill_formed(place: &str, name: &str) -> String {
    format!("{place}: ill-formed scenario name `{name}`")
}

/// A mark found in a source file.
struct Mark<'a> {
    line: usize,
    name: &'a str,
    /// Whether the test under the mark is ignored; `None` if there is no test.
    ignored: Option<bool>,
}

/// Splits a source into its code, with comment lines blanked, and those
/// comments, each with its offset in the code.
fn split(source: &str) -> (String, Vec<(usize, &str)>) {
    let mut code = String::new();
    let mut comments = Vec::new();
    for line in source.split_inclusive('\n') {
        match line.trim_start().strip_prefix("//") {
            Some(comment) => {
                comments.push((code.len(), comment));
                code.push_str(&" ".repeat(line.len() - 1));
                code.push('\n');
            }
            None => code.push_str(line),
        }
    }
    (code, comments)
}

/// Where the bracket that closes an attribute is, in the text after its `#[`.
fn closing(text: &str) -> Option<usize> {
    let mut depth = 0;
    for (at, byte) in text.bytes().enumerate() {
        match byte {
            b'[' => depth += 1,
            b']' if depth == 0 => return Some(at),
            b']' => depth -= 1,
            _ => {}
        }
    }
    None
}

/// The attributes right before and right after `at`, without their brackets.
fn attributes(code: &str, at: usize) -> Vec<&str> {
    let mut found = Vec::new();
    let mut before = code[..at].trim_end();
    while before.ends_with(']') {
        let opening = before.rmatch_indices("#[").map(|(open, _)| open);
        let mut closed = opening.filter(|open| {
            let inner = &before[open + 2..];
            closing(inner) == Some(inner.len() - 1)
        });
        let Some(open) = closed.next() else { break };
        found.push(&before[open + 2..before.len() - 1]);
        before = before[..open].trim_end();
    }
    let mut after = code[at..].trim_start();
    while let Some(inner) = after.strip_prefix("#[") {
        let Some(end) = closing(inner) else { break };
        found.push(&inner[..end]);
        after = inner[end + 1..].trim_start();
    }
    found
}

/// The path of an attribute, such as `ignore` in `ignore = "slow"`.
fn path_of(attribute: &str) -> &str {
    let path = attribute.split(['(', '=']).next();
    path.unwrap_or_default().trim()
}

/// `#[test]`, or an attribute like `#[tokio::test]`.
fn is_test(attribute: &str) -> bool {
    path_of(attribute).rsplit("::").next() == Some("test")
}

fn marks(source: &str) -> Vec<Mark<'_>> {
    let (code, comments) = split(source);
    let marks = comments.into_iter().filter_map(|(at, comment)| {
        let name = comment.trim_start().strip_prefix("scenario:")?.trim();
        let attributes = attributes(&code, at);
        Some(Mark {
            line: code[..at].matches('\n').count() + 1,
            name,
            ignored: (attributes.iter().any(|a| is_test(a)))
                .then(|| attributes.iter().any(|a| path_of(a) == "ignore")),
        })
    });
    marks.collect()
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| cannot_read(path, error))
}

fn cannot_read(path: &Path, error: std::io::Error) -> String {
    format!("cannot read {}: {error}", path.display())
}

/// Adds every `.rs` file under `folder`, at any depth.
fn sources(folder: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(folder).map_err(|error| cannot_read(folder, error))? {
        let path = entry.map_err(|error| cannot_read(folder, error))?.path();
        let metadata = fs::metadata(&path).map_err(|error| cannot_read(&path, error))?;
        if metadata.is_dir() {
            sources(&path, found)?;
        } else if path.extension() == Some("rs".as_ref()) {
            found.push(path);
        }
    }
    Ok(())
}

/// What the comparison found.
struct Report {
    /// Scenarios whose tests are all ignored.
    not_carried_out: Vec<String>,
    /// Every disagreement between the document and the tests.
    problems: Vec<String>,
}

/// Compares the document under `root` with the marks in `root/crates`.
/// An error means that something could not be read.
fn check(root: &Path) -> Result<Report, String> {
    let document = read(&root.join(DOCUMENT))?;
    let mut problems = Vec::new();
    let mut scenarios: Vec<(usize, &str)> = Vec::new();
    for (line, name) in headings(&document) {
        if !well_formed(name) {
            problems.push(ill_formed(&format!("{DOCUMENT}:{line}"), name));
            continue;
        }
        match scenarios.iter().find(|(_, known)| *known == name) {
            Some((first, _)) => problems.push(format!(
                "{DOCUMENT}:{line}: scenario `{name}` is already at line {first}"
            )),
            None => scenarios.push((line, name)),
        }
    }
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files)?;
    files.sort();
    // Each marked name, and whether one of its tests runs.
    let mut tested = BTreeMap::new();
    for path in &files {
        let shown = path.strip_prefix(root).unwrap_or(path).display();
        for mark in marks(&read(path)?) {
            let (line, name) = (mark.line, mark.name);
            if !well_formed(name) {
                problems.push(ill_formed(&format!("{shown}:{line}"), name));
                continue;
            }
            if !scenarios.iter().any(|(_, scenario)| *scenario == name) {
                problems.push(format!(
                    "{shown}:{line}: no scenario `{name}` in {DOCUMENT}"
                ));
            }
            let Some(ignored) = mark.ignored else {
                problems.push(format!("{shown}:{line}: no test follows the mark `{name}`"));
                continue;
            };
            *tested.entry(name.to_string()).or_insert(false) |= !ignored;
        }
    }
    let mut not_carried_out = Vec::new();
    for (line, name) in scenarios {
        match tested.get(name) {
            Some(true) => {}
            Some(false) => not_carried_out.push(name.to_string()),
            None => problems.push(format!("{DOCUMENT}:{line}: scenario `{name}` has no test")),
        }
    }
    Ok(Report {
        not_carried_out,
        problems,
    })
}

/// Runs the command on this repository, or on the tree given as the argument.
pub fn run(args: Vec<OsString>) -> ExitCode {
    let root = match args.as_slice() {
        [] => Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")),
        [root] => Path::new(root),
        _ => {
            eprintln!("usage: cargo xtask scenarios [<root>]");
            return ExitCode::from(2);
        }
    };
    let report = match check(root) {
        Ok(report) => report,
        Err(message) => {
            eprintln!("scenarios: {message}");
            return ExitCode::FAILURE;
        }
    };
    if !report.not_carried_out.is_empty() {
        let names = report.not_carried_out.join("\n  ");
        println!("scenarios not carried out:\n  {names}");
    }
    if report.problems.is_empty() {
        ExitCode::SUCCESS
    } else {
        let problems = report.problems.join("\n  ");
        eprintln!("scenarios: check failed:\n  {problems}");
        ExitCode::FAILURE
    }
}
