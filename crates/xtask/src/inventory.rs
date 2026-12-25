//! Reads `BORROWED.md`: what is copied here, the sources, and what was decided
//! about each file.

use std::collections::BTreeSet;

fn unclear(line: &str) -> String {
    format!("BORROWED.md: unclear: {line}")
}

/// The text between `## <title>` and the next heading of that level.
pub fn section<'a>(inventory: &'a str, title: &str) -> Result<&'a str, String> {
    let heading = format!("\n## {title}\n");
    let (_, rest) = inventory
        .split_once(&heading)
        .ok_or_else(|| format!("BORROWED.md has no section `{title}`"))?;
    Ok(rest.split("\n## ").next().unwrap_or(rest))
}

pub fn is_hash(text: &str, len: usize) -> bool {
    text.len() == len && text.chars().all(|c| matches!(c, '0'..='9' | 'a'..='f'))
}

/// Some lines of a file at a commit, written as in a provenance line:
/// `<repository> <path>#L<first>-L<last> at <commit>, <license>`. The commit is a
/// whole hash, by SHA-256 as in all these repositories.
#[derive(Debug)]
pub struct Source<'a> {
    pub repository: &'a str,
    pub path: &'a str,
    pub first: usize,
    pub last: usize,
    pub commit: &'a str,
    pub license: &'a str,
}

impl Source<'_> {
    pub fn parse(text: &str) -> Option<Source<'_>> {
        let (rest, license) = text.split_once(", ")?;
        let (rest, commit) = rest.split_once(" at ")?;
        let (file, lines) = rest.split_once("#L")?;
        let (repository, path) = file.split_once(' ')?;
        let (first, last) = lines.split_once("-L")?;
        repository.strip_prefix("oddbench-org/")?;
        let source = Source {
            repository,
            path,
            first: first.parse().ok()?,
            last: last.parse().ok()?,
            commit,
            license,
        };
        // A number can also be written as `+3` or `03`.
        let exact = lines == format!("{}-L{}", source.first, source.last);
        let ordered = 1 <= source.first && source.first <= source.last;
        (exact && ordered && is_hash(commit, 64)).then_some(source)
    }
}

/// Reads a provenance line: `// From <source>.`, or `# From <source>.` in a
/// script.
pub fn origin(line: &str) -> Option<Source<'_>> {
    let text = line.strip_prefix("// From ");
    let text = text.or_else(|| line.strip_prefix("# From "))?;
    Source::parse(text.strip_suffix('.')?)
}

/// Whether the text says that something comes from another repository, in whatever
/// form. The bare name of a project passes, and so do a plain link and a short
/// hash without the name of the organisation.
pub fn names_source(text: &str) -> bool {
    let lower = text.to_lowercase();
    let mut others = lower.split("oddbench-org/").skip(1);
    let other = others.any(|rest| !rest.starts_with("capsella"));
    let mut ranges = text.split("#L").skip(1);
    let lines = ranges.any(|rest| rest.starts_with(|c: char| c.is_ascii_digit()));
    let words: Vec<&str> = lower.split(|c: char| !c.is_alphanumeric()).collect();
    let hash = words
        .iter()
        .any(|word| is_hash(word, 40) || is_hash(word, 64));
    let placed = words.contains(&"from") || words.contains(&"at");
    placed && (other || lines || hash) || other && (lines || !text.contains("://"))
}

/// What `In this repository` lists: files, each with every provenance line in it.
pub fn copies(inventory: &str) -> Result<BTreeSet<(&str, &str)>, String> {
    let mut files = Vec::new();
    let mut copies = BTreeSet::new();
    for line in section(inventory, "In this repository")?.lines() {
        let item = line.strip_prefix("- `");
        files.extend(item.and_then(|item| Some(item.split_once('`')?.0)));
        let quoted = line.trim().strip_prefix('`');
        let quoted = quoted.and_then(|line| line.strip_suffix('`'));
        match (files.last(), quoted.filter(|line| origin(line).is_some())) {
            (Some(file), Some(line)) => _ = copies.insert((*file, line)),
            (_, None) if !names_source(line) => {}
            _ => return Err(unclear(line)),
        }
    }
    files.retain(|file| !copies.iter().any(|(listed, _)| listed == file));
    if let [file, ..] = files[..] {
        return Err(format!("BORROWED.md: no provenance line for `{file}`"));
    }
    Ok(copies)
}

/// What was decided about one source. The reason stands indented below:
/// ``- <decision>, for `<part of Capsella>`: `<source>` ``.
#[derive(Debug)]
pub struct Item<'a> {
    pub topic: &'a str,
    pub decision: &'a str,
    pub goes_to: &'a str,
    pub source: Source<'a>,
    pub reason: String,
}

impl Item<'_> {
    fn parse<'a>(topic: &'a str, line: &'a str) -> Option<Item<'a>> {
        let (decision, rest) = line.strip_prefix("- ")?.split_once(", for `")?;
        let (goes_to, source) = rest.split_once("`: `")?;
        Some(Item {
            topic,
            decision,
            goes_to,
            source: Source::parse(source.strip_suffix('`')?)?,
            reason: String::new(),
        })
    }
}

/// Every item under `Decisions`. Below its first heading, a line that is neither a
/// heading nor an item nor a reason is an error; above it, an item or any other
/// line that names a source.
pub fn decisions(inventory: &str) -> Result<Vec<Item<'_>>, String> {
    let mut topic = "";
    let mut items: Vec<Item> = Vec::new();
    for line in section(inventory, "Decisions")?.lines() {
        if let Some(title) = line.strip_prefix("### ") {
            topic = title;
        } else if topic.is_empty() {
            if line.starts_with("- ") || names_source(line) {
                return Err(unclear(line));
            }
        } else if line.starts_with("- ") {
            items.push(Item::parse(topic, line).ok_or_else(|| unclear(line))?);
        } else if let Some(reason) = line.strip_prefix("  ") {
            let item = items.last_mut().ok_or_else(|| unclear(line))?;
            item.reason.push_str(reason);
        } else if !line.is_empty() {
            return Err(unclear(line));
        }
    }
    Ok(items)
}

/// What was decided about changes in the sources: each commit with each path. An
/// item is ``- <carried over or not needed>, `<commit>`: `<path>`, `<path>` ``,
/// and its reason stands indented below. Nothing else may stand in the section.
pub fn upstream(inventory: &str) -> Result<BTreeSet<(&str, &str)>, String> {
    let mut decided = BTreeSet::new();
    // The item that still waits for its reason.
    let mut waiting = None;
    for line in section(inventory, "Upstream changes")?.lines() {
        let reason = line.strip_prefix("  ").map(str::trim);
        if line.trim().is_empty() {
            continue;
        }
        // An indented item would pass as a part of the reason above it.
        if !decided.is_empty() && reason.is_some_and(|reason| !reason.starts_with('-')) {
            waiting = None;
            continue;
        }
        if let Some(item) = waiting {
            return Err(format!("BORROWED.md: no reason: {item}"));
        }
        let (commit, paths) = change(line).ok_or_else(|| unclear(line))?;
        decided.extend(paths.into_iter().map(|path| (commit, path)));
        waiting = Some(line);
    }
    match waiting {
        Some(item) => Err(format!("BORROWED.md: no reason: {item}")),
        None => Ok(decided),
    }
}

/// The commit and paths of one such item.
fn change(line: &str) -> Option<(&str, Vec<&str>)> {
    let item = line.strip_prefix("- ")?;
    let (outcome, item) = item.split_once(", `")?;
    let (commit, paths) = item.split_once("`: `")?;
    let paths: Vec<&str> = paths.strip_suffix('`')?.split("`, `").collect();
    let known = ["carried over", "not needed"].contains(&outcome);
    let whole = paths
        .iter()
        .all(|path| !path.is_empty() && !path.contains('`'));
    (known && whole && is_hash(commit, 64)).then_some((commit, paths))
}

/// Whether the owner of the file allowed its release under Apache-2.0.
pub fn permitted(inventory: &str, source: &Source) -> Result<bool, String> {
    let item = format!("\n- `{} {}`: ", source.repository, source.path);
    Ok(section(inventory, "Permissions")?.contains(&item))
}

/// A folder or a file of a source: a row of a table in `Sources`, below the
/// heading that names the repository and the commit.
pub struct Folder<'a> {
    pub repository: &'a str,
    pub commit: &'a str,
    pub path: &'a str,
    pub license: &'a str,
    /// How many tests passed and failed, if anything there runs by itself.
    pub tests: Option<(u32, u32)>,
}

impl Folder<'_> {
    fn holds(&self, source: &Source) -> bool {
        let rest = source.path.strip_prefix(self.path);
        (self.repository, self.commit) == (source.repository, source.commit)
            && rest.is_some_and(|rest| rest.is_empty() || rest.starts_with('/'))
    }
}

/// The folder of the source. A folder inside another one speaks for itself.
pub fn folder_of<'a>(folders: &'a [Folder], source: &Source) -> Option<&'a Folder<'a>> {
    let holding = folders.iter().filter(|folder| folder.holds(source));
    holding.max_by_key(|folder| folder.path.len())
}

pub fn folders(inventory: &str) -> Result<Vec<Folder<'_>>, String> {
    let mut source = ("", "");
    let mut folders = Vec::new();
    for line in section(inventory, "Sources")?.lines() {
        if let Some(title) = line.strip_prefix("### ") {
            source = title
                .trim_matches('`')
                .split_once("` at `")
                .ok_or_else(|| unclear(line))?;
        } else if line.starts_with("| `") {
            let cells = line.trim_matches('|').split('|');
            let cells: Vec<&str> = cells.map(|cell| cell.trim().trim_matches('`')).collect();
            let [path, license, passed, failed, _ignored] = cells[..] else {
                return Err(unclear(line));
            };
            folders.push(Folder {
                repository: source.0,
                commit: source.1,
                path,
                license,
                tests: passed.parse().ok().zip(failed.parse().ok()),
            });
        }
    }
    Ok(folders)
}
