//! `cargo xtask scenarios`, checked through the built binary on sample trees.

use std::fs;
use std::path::PathBuf;
use std::process::{Command, Output};

/// A repository in a temporary folder, removed when dropped.
struct Tree(PathBuf);

impl Tree {
    /// A tree with the document and one test file.
    fn new(name: &str, document: &str, tests: &str) -> Tree {
        let folder = format!("scenarios-{}-{name}", std::process::id());
        let tree = Tree(PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(folder));
        fs::create_dir(&tree.0).expect("cannot create the tree");
        tree.write("docs/scenarios.md", document);
        tree.write("crates/sample/tests/sample.rs", tests);
        tree
    }

    fn write(&self, file: &str, text: &str) {
        let path = self.0.join(file);
        fs::create_dir_all(path.parent().expect("no parent")).expect("cannot create a folder");
        fs::write(path, text).expect("cannot write a file");
    }

    /// Runs the command on the tree; returns its exit code, stdout and stderr.
    fn run(&self) -> (Option<i32>, String, String) {
        text(
            Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
                .arg("scenarios")
                .arg(&self.0)
                .output()
                .expect("cannot run xtask"),
        )
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

fn text(output: Output) -> (Option<i32>, String, String) {
    (
        output.status.code(),
        String::from_utf8_lossy(&output.stdout).into_owned(),
        String::from_utf8_lossy(&output.stderr).into_owned(),
    )
}

#[test]
fn scenario_without_test_fails() {
    let tree = Tree::new(
        "no-test",
        "# Scenarios\n\n### open_vault\n\nGiven a vault.\n\n### close_vault\n",
        "// scenario: close_vault\n#[test]\nfn close() {}\n",
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    let expected = "docs/scenarios.md:3: scenario `open_vault` has no test";
    assert!(errors.contains(expected), "{errors}");
    assert!(!errors.contains("close_vault"), "{errors}");
}

#[test]
fn test_without_scenario_fails() {
    let tree = Tree::new(
        "no-scenario",
        "# Scenarios\n\n### open_vault\n",
        "// scenario: open_vault\n#[test]\nfn a() {}\n\n// scenario: lost\n#[test]\nfn b() {}\n",
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    let expected = "crates/sample/tests/sample.rs:5: no scenario `lost` in docs/scenarios.md";
    assert!(errors.contains(expected), "{errors}");
    assert!(!errors.contains("open_vault"), "{errors}");
}

#[test]
fn ignored_test_is_reported() {
    let tree = Tree::new(
        "ignored",
        "### open_vault\n### close_vault\n### lock_vault\n### wipe_vault\n### seal_vault\n",
        concat!(
            "// scenario: open_vault\n#[test]\n#[ignore]\nfn a() {}\n",
            "// scenario: close_vault\n#[ignore = \"slow [1]\"]\n/// Text.\n#[test]\nfn b() {}\n",
            "// scenario: wipe_vault\n#[test]\n#[ignore =\n    \"slow\"]\nfn c() {}\n",
            // One test that runs is enough.
            "// scenario: lock_vault\n#[test]\n#[ignore]\nfn d() {}\n",
            "// scenario: lock_vault\n#[test]\nfn e() {}\n",
            // The order of the two does not matter.
            "// scenario: seal_vault\n#[test]\nfn f() {}\n",
            "// scenario: seal_vault\n#[test]\n#[ignore]\nfn g() {}\n",
        ),
    );

    let (code, output, errors) = tree.run();

    assert_eq!(code, Some(0), "{errors}");
    let expected = "scenarios not carried out:\n  open_vault\n  close_vault\n  wipe_vault\n";
    assert_eq!(output, expected);
}

#[test]
fn mark_without_test_fails() {
    let tree = Tree::new(
        "no-follower",
        "### open_vault\n### close_vault\n",
        concat!(
            "// scenario: open_vault\nfn helper() {}\n#[test]\nfn a() {}\n",
            "// scenario: close_vault\n#[tokio::test(flavor = \"x\")]\nasync fn b() {}\n",
            "// scenario: open_vault\n#[cfg(test)]\nmod tests {}\n",
            "// scenario: open_vault\n",
        ),
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    for line in [1, 8, 11] {
        let expected = format!("sample.rs:{line}: no test follows the mark `open_vault`");
        assert!(errors.contains(&expected), "{errors}");
    }
    assert!(errors.contains("`open_vault` has no test"), "{errors}");
    assert!(!errors.contains("close_vault"), "{errors}");
}

#[test]
fn attributes_above_the_mark_count() {
    let tree = Tree::new(
        "above",
        "### open_vault\n### close_vault\n",
        concat!(
            "#[ignore]\n// scenario: open_vault\n#[test]\nfn a() {}\n",
            "#[test]\n#[should_panic(expected = \"[x]\")]\n// scenario: close_vault\nfn b() {}\n",
        ),
    );

    let (code, output, errors) = tree.run();

    assert_eq!(code, Some(0), "{errors}");
    assert_eq!(output, "scenarios not carried out:\n  open_vault\n");
}

#[test]
fn repeated_name_fails() {
    let tree = Tree::new(
        "repeated",
        "### open_vault\n\n### open_vault\n",
        "// scenario: open_vault\n#[test]\nfn a() {}\n",
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    let expected = "docs/scenarios.md:3: scenario `open_vault` is already at line 1";
    assert!(errors.contains(expected), "{errors}");
}

#[test]
fn ill_formed_name_fails() {
    let tree = Tree::new(
        "ill-formed",
        "### Open vault\n###\n### open__vault\n### 2nd_vault\n### vault_2\n",
        concat!(
            "// scenario: vault_2\n#[test]\nfn a() {}\n",
            "// scenario: open-vault\n#[test]\nfn b() {}\n",
            "// scenario:\n#[test]\nfn c() {}\n",
        ),
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    for place in [
        "scenarios.md:1",
        "scenarios.md:2",
        "scenarios.md:3",
        "scenarios.md:4",
        "sample.rs:4",
        "sample.rs:7",
    ] {
        let expected = format!("{place}: ill-formed scenario name");
        assert!(errors.contains(&expected), "{place}: {errors}");
    }
    // Nothing else is said about these names.
    assert_eq!(errors.lines().count(), 7, "{errors}");
}

#[test]
fn text_in_literals_is_not_a_mark() {
    let tree = Tree::new(
        "literals",
        "### open_vault\n",
        concat!(
            "const A: &str = \"\\\"\n// scenario: in_a_string\n\";\n",
            "const B: &str = r#\"\"\n// scenario: in_a_raw_string\n\"#;\n",
            "/* /* nested */\n// scenario: in_a_block_comment\n*/\n",
            "const C: [char; 4] = ['\\'', 'é','\"','\\\"'];\n",
            "// scenario: open_vault\n#[test] // [\n#[ignore]\nfn a<'a>() {}\n",
        ),
    );

    let (code, output, errors) = tree.run();

    assert_eq!(code, Some(0), "{errors}");
    assert_eq!(output, "scenarios not carried out:\n  open_vault\n");
}

#[test]
fn unfinished_literal_fails() {
    let tree = Tree::new("unfinished", "", "const A: &str = \"\n");

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(
        errors.contains("sample.rs: unfinished literal or comment"),
        "{errors}"
    );
}

#[test]
fn build_output_is_not_scanned() {
    let tree = Tree::new("target", "### deep_one\n", "");
    let mark = |name| format!("// scenario: {name}\n#[test]\nfn a() {{}}\n");
    tree.write("crates/sample/src/a/b/c.rs", &mark("deep_one"));
    tree.write("crates/sample/target/debug/gen.rs", &mark("generated"));

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(0), "{errors}");
}

#[test]
fn empty_registry_passes() {
    let document = "# Scenarios\n\nAs in:\n\n    ### open_vault\n\n## Registry\n";
    let tree = Tree::new("empty", document, "");

    let (code, output, errors) = tree.run();

    assert_eq!(code, Some(0), "{errors}");
    assert_eq!(output, "scenarios: there are none in docs/scenarios.md\n");
}

#[test]
fn unreadable_input_fails() {
    let fails = |tree: Tree, what: &str| {
        let (code, _, errors) = tree.run();
        assert_eq!(code, Some(1), "{what}: {errors}");
        assert!(errors.contains("cannot read "), "{what}: {errors}");
        assert!(errors.contains(what), "{what}: {errors}");
    };

    let tree = Tree::new("no-document", "", "");
    fs::remove_file(tree.0.join("docs/scenarios.md")).expect("cannot remove");
    fails(tree, "scenarios.md");

    let tree = Tree::new("no-crates", "", "");
    fs::remove_dir_all(tree.0.join("crates")).expect("cannot remove");
    fails(tree, "crates");

    let tree = Tree::new("not-text", "", "");
    fs::write(tree.0.join("crates/sample/tests/bytes.rs"), [0xff]).expect("cannot write");
    fails(tree, "bytes.rs");

    // A link that leads nowhere stands for anything that cannot be opened.
    #[cfg(unix)]
    {
        let tree = Tree::new("broken-link", "", "");
        let link = tree.0.join("crates/sample/gone");
        std::os::unix::fs::symlink("nowhere", link).expect("cannot link");
        fails(tree, "gone");
    }
}

#[test]
fn every_problem_is_listed() {
    let tree = Tree::new(
        "every-problem",
        "### open_vault\n### close_vault\n",
        "// scenario: lost\n#[test]\nfn a() {}\n// scenario: astray\n",
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    for expected in [
        "sample.rs:1: no scenario `lost`",
        "sample.rs:4: no scenario `astray`",
        "sample.rs:4: no test follows the mark `astray`",
        "scenarios.md:1: scenario `open_vault` has no test",
        "scenarios.md:2: scenario `close_vault` has no test",
    ] {
        assert!(errors.contains(expected), "{expected}: {errors}");
    }
}

#[test]
fn this_repository_passes() {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .arg("scenarios")
        .output()
        .expect("cannot run xtask");

    let (code, _, errors) = text(output);
    assert_eq!(code, Some(0), "{errors}");
}

#[test]
fn second_argument_is_a_usage_error() {
    let output = Command::new(env!("CARGO_BIN_EXE_capsella-xtask"))
        .args(["scenarios", "one", "two"])
        .output()
        .expect("cannot run xtask");

    let (code, _, errors) = text(output);
    assert_eq!(code, Some(2), "{errors}");
    assert!(errors.contains("usage: cargo xtask scenarios"), "{errors}");
}

#[test]
fn only_a_comment_line_is_a_mark() {
    let tree = Tree::new(
        "own-line",
        "### open_vault\n",
        "#[test]\nfn a() {} // scenario: open_vault\n/// scenario: open_vault\n#[test]\nfn b() {}\n",
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("`open_vault` has no test"), "{errors}");
}

/// Markdown allows up to three spaces before a heading.
#[test]
fn indented_heading_is_a_scenario() {
    let tree = Tree::new("indented", "   ### open_vault\n", "");

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("`open_vault` has no test"), "{errors}");
}

#[test]
fn brackets_inside_an_attribute_do_not_end_it() {
    let tree = Tree::new(
        "brackets",
        "### open_vault\n",
        "// scenario: open_vault\n#[test]\n#[values([1], [2])]\n#[ignore]\nfn a() {}\n",
    );

    let (code, output, errors) = tree.run();

    assert_eq!(code, Some(0), "{errors}");
    assert_eq!(output, "scenarios not carried out:\n  open_vault\n");
}

#[test]
fn file_may_end_in_a_comment() {
    let tree = Tree::new(
        "last-comment",
        "### open_vault\n",
        "// scenario: open_vault\n#[test]\nfn a() {}\n// No newline after this.",
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(0), "{errors}");
}

#[test]
fn attribute_that_only_ends_in_test_is_not_one() {
    let tree = Tree::new(
        "not-a-test",
        "### open_vault\n",
        "// scenario: open_vault\n#[not_a_test]\nfn a() {}\n",
    );

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    assert!(errors.contains("no test follows"), "{errors}");
}

#[test]
fn heading_without_a_space_is_ill_formed() {
    let document = "###open_vault\n#### Deeper\n####Also deeper\n";
    let tree = Tree::new("no-space", document, "");

    let (code, _, errors) = tree.run();

    assert_eq!(code, Some(1), "{errors}");
    let expected = "docs/scenarios.md:1: ill-formed scenario name `###open_vault`";
    assert!(errors.contains(expected), "{errors}");
    // The fourth level headings are not scenarios.
    assert_eq!(errors.lines().count(), 2, "{errors}");
}
