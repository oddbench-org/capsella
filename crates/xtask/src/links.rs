//! Every relative link in the Markdown files of the repository leads somewhere.

use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use pulldown_cmark::{Event, LinkType, Options, Parser, Tag};

/// The files that git tracks, relative to `root`, which must be the top of a
/// checkout: git is not left to look for one further up.
fn tracked(root: &Path) -> Result<Vec<String>, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["--git-dir=.git", "--work-tree=.", "ls-files", "-z"])
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git ls-files failed: {}", message.trim()));
    }
    let list = String::from_utf8(output.stdout).map_err(|_| "a file name is not UTF-8")?;
    Ok(list.split_terminator('\0').map(str::to_string).collect())
}

/// Whether the link points to the web or to a mail box.
fn external(link: &str) -> bool {
    let scheme = link.split_once(':').map(|(scheme, _)| scheme);
    scheme.is_some_and(|scheme| {
        ["http", "https", "mailto"]
            .iter()
            .any(|known| scheme.eq_ignore_ascii_case(known))
    })
}

/// The destinations of the links and images, with their line numbers.
fn parse(text: &str) -> Vec<(usize, String)> {
    let mut links = Vec::new();
    let line = |at: usize| text[..at].matches('\n').count() + 1;
    let options = Options::ENABLE_TABLES
        | Options::ENABLE_FOOTNOTES
        | Options::ENABLE_YAML_STYLE_METADATA_BLOCKS;
    let parser = Parser::new_ext(text, options);
    for (event, range) in parser.into_offset_iter() {
        if let Event::Start(
            Tag::Link {
                link_type: LinkType::Inline | LinkType::Autolink,
                dest_url,
                ..
            }
            | Tag::Image {
                link_type: LinkType::Inline,
                dest_url,
                ..
            },
        ) = event
        {
            links.push((line(range.start), dest_url.to_string()));
        }
    }
    links
}

fn markdown(file: &str) -> bool {
    Path::new(file)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

fn read(root: &Path, file: &str) -> Result<String, String> {
    fs::read_to_string(root.join(file)).map_err(|error| format!("cannot read {file}: {error}"))
}

/// Checks the links of every tracked Markdown file under `root`.
fn check(root: &Path) -> Result<(), String> {
    let mut problems = Vec::new();
    for file in &tracked(root)? {
        if !markdown(file) {
            continue;
        }
        let folder = root.join(file);
        let folder = folder.parent().unwrap_or(root);
        for (line, link) in parse(&read(root, file)?) {
            if !external(&link) && !folder.join(&link).exists() {
                problems.push(format!("{file}:{line}: dead link `{link}`"));
            }
        }
    }
    if problems.is_empty() {
        Ok(())
    } else {
        Err(format!("check failed:\n  {}", problems.join("\n  ")))
    }
}

/// Runs the command on this repository, or on the tree given as the argument.
pub fn run(args: Vec<OsString>) -> ExitCode {
    let root = match args.as_slice() {
        [] => Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../..")),
        [root] => Path::new(root),
        _ => {
            eprintln!("usage: cargo xtask links [<root>]");
            return ExitCode::from(2);
        }
    };
    match check(root) {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("links: {message}");
            ExitCode::FAILURE
        }
    }
}
