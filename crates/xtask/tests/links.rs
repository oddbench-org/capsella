//! `cargo xtask links`, checked through the built binary on sample trees.

use std::fs;
use std::path::PathBuf;
use std::process::Command;

/// A folder that git must treat on its own, whatever surrounds the tests.
fn command(program: &str) -> Command {
    let mut command = Command::new(program);
    // Set by git for its hooks: they point at the outer repository.
    for name in ["GIT_DIR", "GIT_WORK_TREE", "GIT_INDEX_FILE"] {
        command.env_remove(name);
    }
    command
}

/// A git checkout in a temporary folder, removed when dropped.
struct Tree(PathBuf);

impl Tree {
    /// A checkout in which the given files are tracked.
    fn new(name: &str, files: &[(&str, &str)]) -> Tree {
        let folder = format!("links-{}-{name}", std::process::id());
        let tree = Tree(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(folder));
        fs::create_dir(&tree.0).expect("cannot create the tree");
        for (file, text) in files {
            tree.write(file, text.as_bytes());
        }
        tree.git(&["init", "--quiet"]);
        tree.git(&["add", "--all", "--force"]);
        tree
    }

    fn write(&self, file: &str, text: &[u8]) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().expect("no parent")).expect("cannot create a folder");
        fs::write(path, text).expect("cannot write a file");
    }

    fn git(&self, args: &[&str]) {
        let status = command("git").arg("-C").arg(&self.0).args(args).status();
        assert!(status.expect("cannot run git").success(), "git {args:?}");
    }

    /// Runs the command on the tree; returns its exit code and stderr.
    fn run(&self) -> (Option<i32>, String) {
        let output = command(env!("CARGO_BIN_EXE_capsella-xtask"))
            .arg("links")
            .arg(&self.0)
            .output()
            .expect("cannot run xtask");
        let errors = String::from_utf8_lossy(&output.stderr).into_owned();
        (output.status.code(), errors)
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

#[test]
fn dead_inline_link_is_reported() {
    let good = Tree::new(
        "inline-good",
        &[
            (
                "README.md",
                "See [a](docs/a.md), [docs](docs/), ![b](b.png).\n",
            ),
            ("docs/a.md", "No links, only [brackets] (and these).\n"),
            ("b.png", ""),
        ],
    );
    assert_eq!(good.run(), (Some(0), String::new()));

    let image = Tree::new("inline-image", &[("docs/a.MD", "![b](b.png)\n")]);
    let (code, errors) = image.run();
    assert_eq!(code, Some(1), "{errors}");
    assert!(
        errors.contains("docs/a.MD:1: dead link `b.png`"),
        "{errors}"
    );
}

#[test]
fn every_dead_link_is_listed() {
    let tree = Tree::new(
        "every",
        &[
            ("a.md", "[x](one)\n\n[y](two) [z](three)\n"),
            ("b.md", "[w](four)\n"),
        ],
    );

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    for expected in [
        "a.md:1: dead link `one`",
        "a.md:3: dead link `two`",
        "a.md:3: dead link `three`",
        "b.md:1: dead link `four`",
    ] {
        assert!(errors.contains(expected), "{expected}: {errors}");
    }
}

/// The tree is inside this repository's `target/`, so git would find the outer
/// checkout, which tracks nothing there.
#[test]
fn outside_checkout_is_an_error() {
    let tree = Tree::new("no-checkout", &[("a.md", "[x](gone)\n")]);
    fs::remove_dir_all(tree.0.join(".git")).expect("cannot remove .git");

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("git ls-files failed"), "{errors}");
}

/// `git ls-files` alone lists the folder it is started in, and no more.
#[test]
fn whole_repository_is_checked_from_a_subfolder() {
    let tree = Tree::new("subfolder", &[("a.md", "[x](gone)\n"), ("sub/b", "")]);

    let output = command(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("links")
        .arg(&tree.0)
        .current_dir(tree.0.join("sub"))
        .output()
        .expect("cannot run xtask");

    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(1), "{errors}");
    assert!(errors.contains("a.md:1: dead link `gone`"), "{errors}");
}

#[test]
fn unreadable_file_is_an_error() {
    let tree = Tree::new("unreadable", &[("a.md", ""), ("b.md", "")]);
    tree.write("a.md", b"\xff");

    let (code, errors) = tree.run();
    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("cannot read a.md"), "{errors}");

    fs::remove_file(tree.0.join("a.md")).expect("cannot remove a file");
    let (code, errors) = tree.run();
    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("cannot read a.md"), "{errors}");
}

#[test]
fn web_links_are_not_opened() {
    let text = "[a](http://x.invalid/) [b](HTTPS://x.invalid/a.md#b) [c](mailto:a@x.invalid)\n";
    let tree = Tree::new("web", &[("a.md", text)]);
    assert_eq!(tree.run(), (Some(0), String::new()));

    let other = Tree::new(
        "scheme",
        &[("a.md", "[a](ftp://x.invalid/) <ftp://y.invalid/>\n")],
    );
    let (code, errors) = other.run();
    assert_eq!(code, Some(1), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 2, "{errors}");
}

/// A target on this disk only is as dead as a missing one.
#[test]
fn target_outside_repository_is_reported() {
    let folder = format!("links-{}-outside", std::process::id());
    let text =
        format!("[a](../{folder}/a.md) [b](../../{folder}) [c](B.md) [d](local.md) [e](c.md)\n");
    let tree = Tree::new("outside", &[("a.md", &text), ("b.md", ""), ("c.md", "")]);
    tree.write("local.md", b"");
    fs::remove_file(tree.0.join("c.md")).expect("cannot remove a file");
    tree.git(&["rm", "--quiet", "--cached", "c.md"]);
    let back = Tree::new(
        "inside",
        &[("d/a.md", "[up](..) [b](../d/./a.md) [d](.)\n")],
    );
    assert_eq!(back.run(), (Some(0), String::new()));

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 5, "{errors}");
}

#[cfg(unix)]
#[test]
fn symlink_out_of_the_repository_is_dead() {
    let tree = Tree::new("symlink", &[("a.md", "[in](in) [out](out)\n"), ("b", "")]);
    for (link, to) in [("in", "b"), ("out", "..")] {
        std::os::unix::fs::symlink(to, tree.0.join(link)).expect("cannot make a link");
    }
    tree.git(&["add", "--all", "--force"]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:1: dead link `out`"), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 1, "{errors}");
}

#[test]
fn destinations_are_read_as_written_in_markdown() {
    let text =
        "[a](my%20file.md) [b](<my file.md>) [c](x\\(1\\).md) [d](x(1).md \"t\")\n[f](\nx(1).md)\n";
    let files = [
        ("d.md", ""),
        ("my file.md", ""),
        ("x(1).md", ""),
        ("a/b.md", ""),
    ];
    let tree = Tree::new("forms", &files);
    tree.write("d.md", text.as_bytes());
    assert_eq!(tree.run(), (Some(0), String::new()));

    tree.write("d.md", b"[a]()\n");
    let (code, errors) = tree.run();
    assert_eq!(code, Some(1), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 1, "{errors}");
}

#[test]
fn leading_slash_means_the_root() {
    let text = "[t](/top.md) [e](/my%20file.md)\n[x](/a.md)\n";
    let files = [("sub/a.md", text), ("top.md", ""), ("my file.md", "")];
    let tree = Tree::new("slash", &files);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("sub/a.md:2: dead link `/a.md`"), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 1, "{errors}");
}

#[test]
fn slash_after_a_file_is_dead() {
    let tree = Tree::new(
        "trailing",
        &[("a.md", "[d](d/) [f](d/b.md/)\n"), ("d/b.md", "")],
    );

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:1: dead link `d/b.md/`"), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 1, "{errors}");
}

#[test]
fn dead_reference_definition_is_reported() {
    let text = "[a][one] [two]\n\n[one]: a.md\n> - [two]: <two> \"title\"\n  [three]:\n  three\n[^1]: note\n";
    let tree = Tree::new("reference", &[("a.md", text)]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:4: dead link `two`"), "{errors}");
    assert!(errors.contains("a.md:5: dead link `three`"), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 2, "{errors}");
}

#[test]
fn undefined_reference_is_reported() {
    let text = "[guide][guied] [gone][] [plain] [^1]\n\n[^1]: note\n";
    let tree = Tree::new("undefined", &[("a.md", text)]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    for label in ["guied", "gone"] {
        let expected = format!("a.md:1: undefined reference `{label}`");
        assert!(errors.contains(&expected), "{errors}");
    }
    assert_eq!(errors.matches("reference").count(), 2, "{errors}");
}

#[test]
fn anchor_must_match_a_heading() {
    let other = "# Über `links`: a_b, C & D-e ##\n  ### Second\n#not one\n";
    let good = "# Here\n[a](#here) [b](o.md#%C3%BCber-links-a_b-c--d-e) [c](d/o.md#second)\n\
                [d](#) [e](m.rs#L1)\n";
    let files = [("o.md", other), ("d/o.md", other), ("m.rs", "")];
    let tree = Tree::new("anchor", &[("a.md", good), files[0], files[1], files[2]]);
    assert_eq!(tree.run(), (Some(0), String::new()));

    tree.write(
        "a.md",
        b"# Here\n[a](#gone) [b](o.md#not-one) [c](d#second) [d](o.md#Second)\n",
    );
    let (code, errors) = tree.run();
    assert_eq!(code, Some(1), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 4, "{errors}");
    assert!(errors.contains("a.md:2: dead link `#gone`"), "{errors}");
}

#[test]
fn repeated_headings_are_numbered() {
    let text = "# A\n## A-1\n## A\n\n[a](#a) [b](#a-1) [c](#a-2)\n";
    let tree = Tree::new("repeated", &[("a.md", text)]);
    assert_eq!(tree.run(), (Some(0), String::new()));

    tree.write("a.md", format!("{text}[d](#a-3)\n").as_bytes());
    assert_eq!(tree.run().0, Some(1));
}

/// An anchor comes from what the heading looks like, not from how it is typed.
#[test]
fn anchor_is_built_from_the_rendered_heading() {
    let text = "# _a_\n# [b](a.md)\n# <i>c</i>\n# d&amp;e\n<!--\n# f\n-->\n# `_g` h_i <1 & j\n\
                # k ![l](x.png)\n# T ![b][i]\ntwo\nlines\n===\n\n[i]: x.png\n<pre>\n# p\n</pre>\n\n\
                [ok](#a) [ok](#b) [ok](#c) [ok](#de) [ok](#_g-h_i-1--j) [ok](#k-) [ok](#t-) [ok](#twolines)\n\
                [a](#_a_) [b](#bamd) [c](#icic) [d](#dampe) [f](#f) [p](#p) [l](#k-l) [i](#t-b) [t](#two-lines)\n";
    let tree = Tree::new("rendered", &[("a.md", text), ("x.png", "")]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert_eq!(errors.matches("a.md:21: dead link").count(), 9, "{errors}");
    assert_eq!(errors.matches("dead link").count(), 9, "{errors}");
}

#[test]
fn anchor_keeps_combining_accents() {
    // U+FE0F, which picks the emoji look of a sign, and U+200D, which joins two
    // signs, are kept like accents.
    let text = "# e\u{301}\n# \u{2764}\u{fe0f} Sponsors\n\
                # \u{1f468}\u{200d}\u{1f4bb} Code\n\n\
                [a](#e%CC%81) [b](#\u{fe0f}-sponsors) [c](#\u{200d}-code)\n";
    let tree = Tree::new("accent", &[("a.md", text)]);
    assert_eq!(tree.run(), (Some(0), String::new()));
}

#[test]
fn code_is_not_a_link() {
    let text = "`[a](x)` ``[b](`x)`` \\` [ok](a.md)\n\n```md\n[c](x)\n~~~\n# Inside\n```\n\
                \n  ~~~~\n[d](x)\n```\n  ~~~~~\n";
    let tree = Tree::new("code", &[("a.md", text)]);
    assert_eq!(tree.run(), (Some(0), String::new()));

    tree.write(
        "a.md",
        format!("{text}[e](gone) [f](#inside) ``` `[g](x)\n").as_bytes(),
    );
    let (code, errors) = tree.run();
    assert_eq!(code, Some(1), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 3, "{errors}");
    assert!(errors.contains("a.md:13: dead link `gone`"), "{errors}");
}

/// A span that ends on a later line shifts the pairs of backticks there.
#[test]
fn stray_backtick_hides_no_link() {
    let text = "a `b\nc` [d](one) `e`\n\n`f` [g](x)`\n# h ` i\n`[j](x)`\n\n\
                | a | b |\n|---|---|\n| ` | [k](two) ` |\n";
    let tree = Tree::new("stray", &[("a.md", text), ("x", "")]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:2: dead link `one`"), "{errors}");
    assert!(errors.contains("a.md:10: dead link `two`"), "{errors}");
    assert_eq!(errors.matches("dead link").count(), 2, "{errors}");
}

#[test]
fn number_sign_alone_starts_no_heading() {
    let tree = Tree::new("number", &[("a.md", "a `b\n#1 c` [d](gone) `e`\n")]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:2: dead link `gone`"), "{errors}");
}

#[test]
fn non_ascii_next_to_backticks_is_read() {
    let text = "see `\u{fc}` and `a \u{2192} b`\na ` b \u{2014} c [x](gone)\n";
    let tree = Tree::new("non-ascii", &[("a.md", text)]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:2: dead link `gone`"), "{errors}");
}

/// The closing fence of a list item must not open a block of its own.
#[test]
fn fence_in_a_list_item_hides_nothing() {
    let text = "1. ```sh\n   # build\n   ```\n\nSee [x](gone) and [y](#build).\n\n\
                2. ```sh\n   cargo test\n   ```\n";
    let tree = Tree::new("list-fence", &[("a.md", text)]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:5: dead link `gone`"), "{errors}");
    assert!(errors.contains("a.md:5: dead link `#build`"), "{errors}");
}

/// Two `---` lines in the middle of a file are two rules, not front matter.
#[test]
fn text_between_rules_is_not_skipped() {
    let text = "text\n\n---\nSee [x](gone.md).\n\nMore [y](gone2.md).\n\n---\n";
    let tree = Tree::new("rules", &[("a.md", text)]);

    let (code, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("a.md:4: dead link `gone.md`"), "{errors}");
    assert!(errors.contains("a.md:6: dead link `gone2.md`"), "{errors}");
}

#[test]
fn more_than_one_root_is_a_usage_error() {
    let status = command(env!("CARGO_BIN_EXE_capsella-xtask"))
        .args(["links", ".", "."])
        .output()
        .expect("cannot run xtask");

    assert_eq!(status.status.code(), Some(2));
}

#[test]
fn no_dead_links() {
    let output = command(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("links")
        .output()
        .expect("cannot run xtask");

    let errors = String::from_utf8_lossy(&output.stderr);
    assert_eq!(output.status.code(), Some(0), "{errors}");
}
