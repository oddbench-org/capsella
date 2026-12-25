//! Borrowed code is what its provenance line says, `BORROWED.md` lists it, and the
//! license of the source allows it to be there.
//!
//! A provenance line is a comment of its own above the code; `AGENTS.md` shows
//! the form. A file counts after `git add`.
//!
//! In the oldest commit that has the line, the code below it must equal the lines
//! of the source, which is read from its clone beside this repository, and must not
//! go on with the next ones. Later commits may change, move or split the code, but
//! not the line: another line is another copy. Without that commit or the clone the
//! check fails. If the source has a `NOTICE`, its text must be part of the one here.
//!
//! A borrowed Rust file must be in a crate, except in the commit that brings it:
//! `mod` lines lead to it from a target that cargo finds by its place.
//!
//! What the command cannot see:
//! - borrowed code without a provenance line. A comment that looks like one is
//!   reported, unless it only names a project, links to it or gives a short hash
//!   without the name of the organisation;
//! - whether the code below a line still comes from there, and a second copy under
//!   a line that came before;
//! - that a copy goes on, if one of the next two lines is changed;
//! - that `Decisions` says nothing about a copy;
//! - a provenance line in a Markdown file;
//! - in a file that is not Rust, a comment that begins with anything but `#`, `//`,
//!   `/*` or `<!--`, and that one of these belongs to a string: it counts;
//! - whether a file that is not Rust is used, or a `mod` is left out by `cfg`. One
//!   inside `mod name { .. }` is not followed, and neither is `#[path]`: a library
//!   can bring in a file of a program that way;
//! - lists of words and passwords: `tests/inventory.rs` checks them.

use std::collections::{BTreeMap, BTreeSet};
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::ExitCode;

use crate::inventory::{
    Source, copies, decisions, folder_of, folders, names_source, origin, permitted,
};
use crate::licenses::{APACHE, GPL, GPL_CRATES};
use crate::links::{git, markdown, read, tracked};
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

/// What stands below a provenance line, from the first line of its code on.
fn below(text: &str, mut number: usize, source: &Source) -> String {
    let mut lines: Vec<&str> = text.split_inclusive('\n').collect();
    if source.first == 1 && number == 2 && text.starts_with("#!/") {
        // The first line of a script has to stay the first one.
        lines.swap(0, 1);
        number = 1;
    }
    let next = lines.get(number).copied().unwrap_or_default();
    let code = number + usize::from(next.trim_end().ends_with(PERMITTED));
    lines.into_iter().skip(code).collect()
}

/// The commit that brought a provenance line, and what stood below it there, by
/// its place.
struct Copy {
    commit: String,
    below: Vec<(String, String)>,
}

/// Every provenance line that a commit brought, with the oldest such commit.
fn brought(root: &Path) -> Result<BTreeMap<String, Copy>, String> {
    if git(root, &["rev-parse", "--is-shallow-repository"])?.trim() != "false" {
        return Err("the history is cut off, get it with `git fetch --unshallow`".to_string());
    }
    let log = "log -z --reverse --topo-order --root --no-show-signature --no-renames \
               --no-textconv --text -O/dev/null --diff-filter=AM --name-only";
    let mut log: Vec<&str> = log.split_whitespace().collect();
    log.extend(["--format=commit %H", "-GFrom oddbench-org/"]);
    let log = git(root, &log)?;
    let mut copies: BTreeMap<String, Copy> = BTreeMap::new();
    let mut commit = "";
    for part in log.split('\0').map(|part| part.trim_start_matches('\n')) {
        if let Some(hash) = part.strip_prefix("commit ") {
            commit = hash;
        } else if !part.is_empty() && !markdown(part) {
            let text = git(root, &["cat-file", "blob", &format!("{commit}:{part}")])?;
            for (number, line) in comments(part, &text)? {
                let Some(source) = origin(line) else { continue };
                let copy = copies.entry(line.to_string()).or_insert_with(|| Copy {
                    commit: commit.to_string(),
                    below: Vec::new(),
                });
                if copy.commit == commit {
                    let place = format!("{part}:{number}");
                    copy.below.push((place, below(&text, number, &source)));
                }
            }
        }
    }
    Ok(copies)
}

/// The first two lines that tell one file from another: the tests of most begin
/// alike, and brackets are everywhere.
fn start<'a>(lines: &[&'a str]) -> Vec<&'a str> {
    let common = ["#[cfg(test)]", "mod tests", "use super::*;"];
    let lines = lines.iter().filter(|line| {
        let begins = |common: &&str| line.trim_start().starts_with(common);
        line.contains(char::is_alphanumeric) && !common.iter().any(begins)
    });
    lines.take(2).copied().collect()
}

/// Compares a copy, as it came, with the lines of the source, and `NOTICE` with
/// the one there. The source is read from its clone beside this repository.
fn compare(root: &Path, source: &Source, copy: Option<&Copy>, notice: &str) -> Result<(), String> {
    let copy = copy.ok_or("cannot be compared: no commit brings this line, commit the copy")?;
    let project = source.repository.trim_start_matches("oddbench-org/");
    let clone = root.join("..").join(project);
    let advice = "clone it beside this repository, or run `git fetch` there";
    let failed = |error| format!("cannot be compared with {project}: {error}: {advice}");
    let show = |path: &str| {
        let file = format!("{}:{path}", source.commit);
        git(&clone, &["cat-file", "blob", &file]).map_err(failed)
    };
    let text = show(source.path)?;
    let lines: Vec<&str> = text.split_inclusive('\n').collect();
    let named = lines.get(source.first - 1..source.last).ok_or_else(|| {
        let count = lines.len();
        format!("cannot be compared with {project}: the file has {count} lines")
    })?;
    for (place, below) in &copy.below {
        let below: Vec<&str> = below.split_inclusive('\n').collect();
        let same = below.iter().zip(named).take_while(|(a, b)| a == b).count();
        let rest = start(&lines[source.last..]);
        let problem = if same < named.len() {
            let line = source.first + same;
            format!("not an exact copy: L{line} of the source differs")
        } else if !rest.is_empty() && start(&below[same..]) == rest {
            format!("the copy goes on after L{}", source.last)
        } else {
            continue;
        };
        return Err(format!(
            "{problem} at {place} in commit {}: rewrite that commit, because a later repair \
             does not count",
            copy.commit
        ));
    }
    let theirs = ["ls-tree", "--name-only", source.commit, "NOTICE"];
    let has_notice = !git(&clone, &theirs).map_err(failed)?.is_empty();
    if has_notice && !notice.contains(&show("NOTICE")?) {
        return Err(format!("`NOTICE` lacks the text of the one in {project}"));
    }
    Ok(())
}

/// Whether cargo finds a target in this file of a package by itself.
fn is_target(file: &str) -> bool {
    let parts: Vec<&str> = file.split('/').collect();
    match parts[..] {
        ["build.rs"] | ["src", "lib.rs" | "main.rs"] => true,
        ["src", "bin", name] | ["tests" | "examples" | "benches", name] => name.ends_with(".rs"),
        ["src", "bin", _, "main.rs"] | ["tests" | "examples" | "benches", _, "main.rs"] => true,
        _ => false,
    }
}

/// The Rust files in some crate: the targets of each package, and the files that
/// `mod` lines lead to from there.
fn compiled(texts: &BTreeMap<&str, String>) -> BTreeSet<String> {
    let packages = texts
        .keys()
        .filter_map(|file| file.strip_suffix("Cargo.toml"));
    let packages: Vec<&str> = packages.collect();
    // Each file with the folder of its modules.
    let mut queue = Vec::new();
    for file in texts.keys() {
        let mut inside = packages
            .iter()
            .filter_map(|package| file.strip_prefix(package));
        if inside.any(is_target) {
            let folder = file.rfind('/').map_or("", |at| &file[..=at]);
            queue.push((file.to_string(), folder.to_string()));
        }
    }
    let mut found = BTreeSet::new();
    while let Some((file, folder)) = queue.pop() {
        let Some(text) = texts.get(file.as_str()) else {
            continue;
        };
        found.insert(file);
        let (mut code, _) = split(text).unwrap_or_default();
        for mark in ["{", "}", ";"] {
            code = code.replace(mark, &format!(" {mark} "));
        }
        let words: Vec<&str> = code.split_whitespace().collect();
        let mut depth = 0;
        for (at, word) in words.iter().enumerate() {
            match (*word, &words[at + 1..]) {
                ("{", _) => depth += 1,
                ("}", _) => depth -= 1,
                ("mod", [name, ";", ..]) if depth == 0 => {
                    let modules = format!("{folder}{name}/");
                    queue.push((format!("{folder}{name}.rs"), modules.clone()));
                    queue.push((format!("{modules}mod.rs"), modules));
                }
                _ => {}
            }
        }
    }
    found
}

/// Every broken rule; an error means that something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let inventory = read(root, "BORROWED.md")?;
    decisions(&inventory)?;
    let listed = copies(&inventory)?;
    let folders = folders(&inventory)?;
    let files = tracked(root)?;
    let mut texts = BTreeMap::new();
    for file in files.iter().filter(|file| !markdown(file)) {
        let bytes = fs::read(root.join(file));
        let bytes = bytes.map_err(|error| format!("cannot read {file}: {error}"))?;
        texts.insert(file.as_str(), String::from_utf8_lossy(&bytes).into_owned());
    }
    let compiled = compiled(&texts);
    let brought = brought(root)?;
    let head = git(root, &["rev-parse", "HEAD"])?;
    let notice = texts.get("NOTICE").map_or("", String::as_str);
    let mut problems = Vec::new();
    let mut here = BTreeSet::new();
    for (file, text) in &texts {
        // The commits that brought the borrowed code in the file.
        let mut commits = Vec::new();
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
            let copy = brought.get(line);
            commits.push(copy.map_or("", |copy| &copy.commit));
            if let Err(message) = compare(root, &source, copy, notice) {
                problems.push(format!("{place}: {message}"));
            }
        }
        if commits.is_empty() || !file.ends_with(".rs") || compiled.contains(*file) {
            continue;
        }
        if commits.contains(&head.trim()) {
            println!("borrowed: {file} is in no crate yet: the next commit must add its `mod`");
        } else {
            problems.push(format!(
                "{file}: borrowed, but in no crate: no `mod` leads to it"
            ));
        }
    }
    for (file, line) in listed.difference(&here) {
        problems.push(format!("BORROWED.md: `{file}` has no line {line}"));
    }
    if problems.is_empty() {
        let lines: BTreeSet<&str> = here.iter().map(|(_, line)| *line).collect();
        println!(
            "borrowed: provenance lines: {}, each compared in the commit that brought it",
            lines.len()
        );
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
