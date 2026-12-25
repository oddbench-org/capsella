//! Every scenario of `docs/scenarios.md` has a test that carries it out.
//!
//! A mark is a comment line of its own, `// scenario: <name>`, above a test.
//! The sources are scanned as text, not parsed as Rust.

use std::collections::BTreeSet;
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
        let is_heading = line.len() - heading.len() < 4 && rest.starts_with([' ', '\t']);
        is_heading.then(|| (index + 1, rest.trim()))
    })
}

/// The names of the marks in a source file, with their lines.
fn marks(source: &str) -> impl Iterator<Item = (usize, &str)> {
    source.lines().enumerate().filter_map(|(index, line)| {
        let comment = line.trim_start().strip_prefix("//")?;
        let name = comment.trim_start().strip_prefix("scenario:")?;
        Some((index + 1, name.trim()))
    })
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

/// Compares the document under `root` with the marks in `root/crates`.
/// Returns every disagreement; an error means something could not be read.
fn check(root: &Path) -> Result<Vec<String>, String> {
    let document = read(&root.join(DOCUMENT))?;
    let scenarios: Vec<_> = headings(&document).collect();
    let mut files = Vec::new();
    sources(&root.join("crates"), &mut files)?;
    files.sort();
    let mut tested = BTreeSet::new();
    let mut problems = Vec::new();
    for path in &files {
        let shown = path.strip_prefix(root).unwrap_or(path).display();
        for (line, mark) in marks(&read(path)?) {
            if !scenarios.iter().any(|(_, name)| *name == mark) {
                problems.push(format!(
                    "{shown}:{line}: no scenario `{mark}` in {DOCUMENT}"
                ));
            }
            tested.insert(mark.to_string());
        }
    }
    for (line, name) in scenarios {
        if !tested.contains(name) {
            problems.push(format!("{DOCUMENT}:{line}: scenario `{name}` has no test"));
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
            eprintln!("usage: cargo xtask scenarios [<root>]");
            return ExitCode::from(2);
        }
    };
    match check(root) {
        Ok(problems) if problems.is_empty() => ExitCode::SUCCESS,
        Ok(problems) => {
            eprintln!("scenarios: check failed:\n  {}", problems.join("\n  "));
            ExitCode::FAILURE
        }
        Err(message) => {
            eprintln!("scenarios: {message}");
            ExitCode::FAILURE
        }
    }
}
