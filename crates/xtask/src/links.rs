//! Every relative link in the Markdown files of the repository leads somewhere.
//!
//! Known limits:
//! - a new file counts only after `git add`;
//! - an anchor on a file that is not Markdown, such as `main.rs#L1`, is not
//!   checked;
//! - HTML links (`href`, `src`) and whatever is inside a comment are not
//!   checked, and HTML headings and anchors (`<h1>`, `<a name>`,
//!   `id`) are not found;
//! - anchors may differ from GitHub's for `²`, and for marks and invisible
//!   characters other than U+0300..U+036F, U+200D and U+FE0F;
//! - some live links are reported: with a query (`i.png?raw=true`), `tel:`,
//!   `ftp:`, `//host`, to a first heading after a byte order mark, and two
//!   brackets in a row in plain text (`x[i][j]`);
//! - `[guide]` without a definition is ordinary text and passes;
//! - front matter is read as ordinary text, so a `#` line in it, or its last
//!   line, counts as a heading.

use std::collections::BTreeMap;
use std::ffi::OsString;
use std::fs;
use std::path::Path;
use std::process::{Command, ExitCode};

use pulldown_cmark::{BrokenLink, CowStr, Event, LinkType, Options, Parser, Tag, TagEnd};

/// What git prints for `root`, which must be the top of a checkout: git is not
/// left to look for one further up. Objects are read as they were committed.
pub(crate) fn git(root: &Path, args: &[&str]) -> Result<String, String> {
    let output = Command::new("git")
        .arg("-C")
        .arg(root)
        .args(["--no-replace-objects", "--git-dir=.git", "--work-tree=."])
        .args(args)
        .output()
        .map_err(|error| format!("cannot run git: {error}"))?;
    if !output.status.success() {
        let message = String::from_utf8_lossy(&output.stderr);
        return Err(format!("git {} failed: {}", args[0], message.trim()));
    }
    String::from_utf8(output.stdout).map_err(|_| format!("git {}: not UTF-8", args[0]))
}

/// The files that git tracks, relative to `root`.
pub(crate) fn tracked(root: &Path) -> Result<Vec<String>, String> {
    let list = git(root, &["ls-files", "-z"])?;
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

/// The text with its percent escapes decoded. One that cannot be read is left
/// as it is.
fn decode(text: &str) -> String {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let [first, tail @ ..] = rest {
        let hex = tail.get(..2).filter(|_| *first == b'%');
        let code = hex
            .and_then(|hex| std::str::from_utf8(hex).ok())
            .and_then(|hex| u8::from_str_radix(hex, 16).ok());
        bytes.push(code.unwrap_or(*first));
        rest = if code.is_some() { &tail[2..] } else { tail };
    }
    String::from_utf8_lossy(&bytes).into_owned()
}

/// Adds the anchor GitHub gives to a heading that reads as `heading`.
fn add_anchor(anchors: &mut Vec<String>, heading: &str) {
    // Combining accents belong to their letters. GitHub keeps U+200D and U+FE0F too.
    let kept = |c: &char| {
        c.is_alphanumeric()
            || " -_".contains(*c)
            || matches!(c, '\u{300}'..='\u{36f}' | '\u{200d}' | '\u{fe0f}')
    };
    let lower = heading.to_lowercase();
    let base = lower.chars().filter(kept).collect::<String>();
    let base = base.replace(' ', "-");
    // A taken one gets a number.
    let (mut anchor, mut number) = (base.clone(), 0);
    while anchors.contains(&anchor) {
        number += 1;
        anchor = format!("{base}-{number}");
    }
    anchors.push(anchor);
}

/// What a Markdown file points to, and what in it can be pointed to.
#[derive(Default)]
struct Document {
    /// Destinations of links, images and reference definitions, with lines.
    links: Vec<(usize, String)>,
    /// Labels of references that have no definition, with lines.
    undefined: Vec<(usize, String)>,
    anchors: Vec<String>,
}

/// Reads a file as GitHub would.
fn parse(text: &str) -> Document {
    let mut document = Document::default();
    let line = |at: usize| text[..at].matches('\n').count() + 1;
    let options = Options::ENABLE_TABLES | Options::ENABLE_FOOTNOTES;
    let mut missing = |broken: BrokenLink<'_>| -> Option<(CowStr<'_>, CowStr<'_>)> {
        // Brackets alone are ordinary text.
        if matches!(broken.link_type, LinkType::Reference | LinkType::Collapsed) {
            let label = broken.reference.to_string();
            document.undefined.push((line(broken.span.start), label));
        }
        None
    };
    let parser = Parser::new_with_broken_link_callback(text, options, Some(&mut missing));
    for (_, definition) in parser.reference_definitions().iter() {
        let start = line(definition.span.start);
        document.links.push((start, definition.dest.to_string()));
    }
    // The text of the heading being read.
    let mut heading: Option<String> = None;
    let mut images = 0;
    for (event, range) in parser.into_offset_iter() {
        match event {
            Event::Start(
                ref tag @ (Tag::Link {
                    link_type: LinkType::Inline | LinkType::Autolink,
                    ref dest_url,
                    ..
                }
                | Tag::Image {
                    link_type: LinkType::Inline,
                    ref dest_url,
                    ..
                }),
            ) => {
                images += usize::from(matches!(tag, Tag::Image { .. }));
                let link = (line(range.start), dest_url.to_string());
                document.links.push(link);
            }
            // A reference image: its link is read at the definition.
            Event::Start(Tag::Image { .. }) => images += 1,
            Event::End(TagEnd::Image) => images -= 1,
            Event::Start(Tag::Heading { .. }) => heading = Some(String::new()),
            Event::End(TagEnd::Heading(_)) => {
                if let Some(heading) = heading.take() {
                    add_anchor(&mut document.anchors, &heading);
                }
            }
            // The alternative text of an image is no part of a heading.
            Event::Text(text) | Event::Code(text) if images == 0 => {
                if let Some(heading) = &mut heading {
                    heading.push_str(&text);
                }
            }
            _ => {}
        }
    }
    document.links.sort();
    document
}

/// Where a link in `file` leads, as git names it; the root is "". `None` if it
/// leaves the repository.
fn resolve(file: &str, link: &str) -> Option<String> {
    // A leading slash means the root of the repository, as it does on GitHub.
    let (from, link) = match link.strip_prefix('/') {
        Some(rest) => ("", rest),
        None => (file.rsplit_once('/').map_or("", |(folder, _)| folder), link),
    };
    let mut parts = Vec::new();
    for part in from.split('/').chain(link.split('/')) {
        match part {
            "" | "." => {}
            ".." => {
                parts.pop()?;
            }
            part => parts.push(part),
        }
    }
    Some(parts.join("/"))
}

/// Whether git tracks the file or a file in the folder, and it is on the disk
/// without leading out of `root`. Names are compared with case.
fn exists(root: &Path, files: &[String], target: &str) -> bool {
    let listed = target.is_empty()
        || files.iter().any(|file| {
            let rest = file.strip_prefix(target);
            rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
        });
    let real = fs::canonicalize(root.join(target));
    let inside = fs::canonicalize(root).and_then(|root| Ok(real?.starts_with(root)));
    listed && inside.unwrap_or(false)
}

pub(crate) fn markdown(file: &str) -> bool {
    Path::new(file)
        .extension()
        .is_some_and(|extension| extension.eq_ignore_ascii_case("md"))
}

pub(crate) fn read(root: &Path, file: &str) -> Result<String, String> {
    fs::read_to_string(root.join(file)).map_err(|error| format!("cannot read {file}: {error}"))
}

/// Whether the link in `file` leads nowhere.
fn dead(
    root: &Path,
    files: &[String],
    documents: &BTreeMap<&str, Document>,
    file: &str,
    link: &str,
) -> bool {
    let (path, anchor) = link.split_once('#').unwrap_or((link, ""));
    let target = match path {
        "" if link.is_empty() => None,
        "" => Some(file.to_string()),
        _ => resolve(file, &decode(path)),
    };
    let Some(target) = target.filter(|target| exists(root, files, target)) else {
        return true;
    };
    let folder = !files.contains(&target);
    if path.ends_with('/') && !folder {
        return true;
    }
    if anchor.is_empty() || !(folder || markdown(&target)) {
        return false;
    }
    let anchor = decode(anchor);
    let found = documents.get(target.as_str());
    folder || !found.is_some_and(|document| document.anchors.contains(&anchor))
}

/// Gives the text of a file of the repository.
type Reader<'a> = dyn FnMut(&str) -> Result<String, String> + 'a;

/// Checks the links of the Markdown files among `files`, which are under `root`.
/// Each is read and parsed once.
fn check(root: &Path, files: &[String], read: &mut Reader) -> Result<(), String> {
    let mut documents = BTreeMap::new();
    for file in files.iter().filter(|file| markdown(file)) {
        documents.insert(file.as_str(), parse(&read(file)?));
    }
    let mut problems = Vec::new();
    for (file, document) in &documents {
        for (line, label) in &document.undefined {
            problems.push(format!("{file}:{line}: undefined reference `{label}`"));
        }
        for (line, link) in &document.links {
            if !external(link) && dead(root, files, &documents, file, link) {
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
    let checked = tracked(root).and_then(|files| check(root, &files, &mut |file| read(root, file)));
    match checked {
        Ok(()) => ExitCode::SUCCESS,
        Err(message) => {
            eprintln!("links: {message}");
            ExitCode::FAILURE
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Parsing a long document again for every link into it takes minutes.
    #[test]
    fn each_file_is_read_once() {
        let root = Path::new(concat!(env!("CARGO_MANIFEST_DIR"), "/../.."));
        let files = ["README.md".to_string(), "SECURITY.md".to_string()];
        let mut reads = Vec::new();
        let mut read = |file: &str| {
            reads.push(file.to_string());
            Ok("# A\n\n[a](#a) [b](#a) [c](README.md#a) [d](SECURITY.md#a)\n".to_string())
        };

        assert_eq!(check(root, &files, &mut read), Ok(()));
        assert_eq!(reads, files);
    }
}
