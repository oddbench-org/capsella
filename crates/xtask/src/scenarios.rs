//! Every scenario of `docs/scenarios.md` has a test that carries it out.
//!
//! A mark is a comment line of its own, `// scenario: <name>`, above a test.
//! The sources are scanned for comments, literals and attributes, not parsed
//! as Rust. Known limits:
//! - a test is a function under `#[test]` or `#[<path>::test]`;
//! - `cfg` and `cfg_attr` are not evaluated, so a test that they leave out or
//!   ignore counts as one that runs;
//! - so does a test that `cargo test` does not run: in a file that no target
//!   compiles, in `examples/` or `benches/`, or in a macro;
//! - every folder named `target` under `crates/` is skipped, even a source
//!   module;
//! - in the document a `###` line is a scenario even inside a fenced block.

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
        if line.len() - heading.len() >= 4 || rest.starts_with('#') {
            return None;
        }
        // Without a space the name keeps the `###`, which makes it ill-formed.
        let spaced = rest.is_empty() || rest.starts_with([' ', '\t']);
        let name = if spaced { rest } else { heading };
        Some((index + 1, name.trim()))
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

/// The length of a string or char in quotes, `None` if it never ends.
fn quoted(rest: &[u8]) -> Option<usize> {
    let mut at = 1;
    while at < rest.len() {
        if rest[at] == rest[0] {
            return Some(at + 1);
        }
        at += if rest[at] == b'\\' { 2 } else { 1 };
    }
    None
}

/// The length of a raw string, zero if `rest` only starts with an `r`.
fn raw_string(rest: &[u8]) -> Option<usize> {
    let hashes = rest[1..].iter().take_while(|&&b| b == b'#').count();
    let open = 1 + hashes;
    if rest.get(open) != Some(&b'"') {
        return Some(0);
    }
    let end = [&b"\""[..], &rest[1..open]].concat();
    let body = &rest[open + 1..];
    let length = body.windows(end.len()).position(|found| found == end)?;
    Some(open + 1 + length + end.len())
}

/// Block comments nest.
fn block_comment(rest: &[u8]) -> Option<usize> {
    let (mut depth, mut at) = (0, 0);
    while at + 1 < rest.len() {
        match &rest[at..at + 2] {
            b"/*" => (depth, at) = (depth + 1, at + 2),
            b"*/" if depth == 1 => return Some(at + 2),
            b"*/" => (depth, at) = (depth - 1, at + 2),
            _ => at += 1,
        }
    }
    None
}

/// The length of the comment or literal that `rest` starts with: zero if it
/// starts with none, `None` if it never ends.
fn skipped(rest: &[u8]) -> Option<usize> {
    match rest {
        [b'/', b'/', ..] => rest.iter().position(|&b| b == b'\n').or(Some(rest.len())),
        [b'/', b'*', ..] => block_comment(rest),
        [b'"', ..] | [b'\'', b'\\', ..] => quoted(rest),
        // A quote right after one character makes it a char, not a lifetime.
        [b'\'', _, tail @ ..] => {
            let more = tail.iter().take_while(|&&b| b & 0xC0 == 0x80).count();
            Some(if tail.get(more) == Some(&b'\'') {
                more + 3
            } else {
                0
            })
        }
        [b'r', ..] => raw_string(rest),
        _ => Some(0),
    }
}

/// Splits a source into its code, with comments and literals blanked, and the
/// comments, each with its offset. `None` if a comment or literal never ends.
pub(crate) fn split(source: &str) -> Option<(String, Vec<(usize, &str)>)> {
    let mut code = source.as_bytes().to_vec();
    let mut comments = Vec::new();
    let mut at = 0;
    while at < code.len() {
        let length = skipped(&source.as_bytes()[at..])?;
        if length == 0 {
            at += 1;
            continue;
        }
        if source[at..].starts_with("//") || source[at..].starts_with("/*") {
            comments.push((at, &source[at..at + length]));
        }
        for byte in &mut code[at..at + length] {
            if *byte != b'\n' {
                *byte = b' ';
            }
        }
        at += length;
    }
    Some((String::from_utf8(code).ok()?, comments))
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

/// The marks of a source file, `None` if it cannot be scanned.
fn marks(source: &str) -> Option<Vec<Mark<'_>>> {
    let (code, comments) = split(source)?;
    let marks = comments.into_iter().filter_map(|(at, comment)| {
        let mut before = source[..at].rsplit('\n');
        let own_line = before.next().is_some_and(|text| text.trim().is_empty());
        let comment = comment.strip_prefix("//").filter(|_| own_line)?;
        let name = comment.trim_start().strip_prefix("scenario:")?.trim();
        let attributes = attributes(&code, at);
        Some(Mark {
            line: code[..at].matches('\n').count() + 1,
            name,
            ignored: (attributes.iter().any(|a| is_test(a)))
                .then(|| attributes.iter().any(|a| path_of(a) == "ignore")),
        })
    });
    Some(marks.collect())
}

fn read(path: &Path) -> Result<String, String> {
    fs::read_to_string(path).map_err(|error| cannot_read(path, error))
}

fn cannot_read(path: &Path, error: std::io::Error) -> String {
    format!("cannot read {}: {error}", path.display())
}

/// Adds every `.rs` file under `folder`, at any depth. Folders named `target`
/// hold build output and are left out.
fn sources(folder: &Path, found: &mut Vec<PathBuf>) -> Result<(), String> {
    for entry in fs::read_dir(folder).map_err(|error| cannot_read(folder, error))? {
        let path = entry.map_err(|error| cannot_read(folder, error))?.path();
        let metadata = fs::metadata(&path).map_err(|error| cannot_read(&path, error))?;
        if metadata.is_dir() {
            if path.file_name() != Some("target".as_ref()) {
                sources(&path, found)?;
            }
        } else if path.extension() == Some("rs".as_ref()) {
            found.push(path);
        }
    }
    Ok(())
}

/// What the comparison found.
struct Report {
    /// How many scenarios the document has.
    scenarios: usize,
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
        let source = read(path)?;
        let marks =
            marks(&source).ok_or_else(|| format!("{shown}: unfinished literal or comment"))?;
        for mark in marks {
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
    let count = scenarios.len();
    let mut not_carried_out = Vec::new();
    for (line, name) in scenarios {
        match tested.get(name) {
            Some(true) => {}
            Some(false) => not_carried_out.push(name.to_string()),
            None => problems.push(format!("{DOCUMENT}:{line}: scenario `{name}` has no test")),
        }
    }
    Ok(Report {
        scenarios: count,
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
        if report.scenarios == 0 {
            println!("scenarios: there are none in {DOCUMENT}");
        }
        ExitCode::SUCCESS
    } else {
        let problems = report.problems.join("\n  ");
        eprintln!("scenarios: check failed:\n  {problems}");
        ExitCode::FAILURE
    }
}
