//! The CI workflow, read line by line: no YAML parser is among the dependencies.

use std::path::Path;

use capsella_xtask::inventory::folders;

/// Only the job `ci` is a required check, so it has to wait for all the others.
#[test]
fn final_job_needs_every_other_job() {
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../.github/workflows/ci.yml");
    let text = std::fs::read_to_string(path).expect("cannot read ci.yml");
    let lines = text.lines().skip_while(|line| *line != "jobs:").skip(1);

    // The jobs are the keys two spaces in.
    let mut others: Vec<&str> = lines
        .clone()
        .filter_map(|line| line.strip_prefix("  "))
        .filter(|key| !key.starts_with([' ', '#']))
        .filter_map(|key| key.split(':').next())
        .filter(|job| *job != "ci")
        .collect();
    others.sort_unstable();
    assert!(!others.is_empty(), "no jobs found");

    let needs = lines
        .skip_while(|line| *line != "  ci:")
        .skip(1)
        .take_while(|line| line.starts_with("    "))
        .find_map(|line| line.strip_prefix("    needs: [")?.strip_suffix(']'))
        .expect("the job `ci` has no `needs: [..]` line");
    let mut needs: Vec<&str> = needs.split(',').map(str::trim).collect();
    needs.sort_unstable();

    assert_eq!(needs, others);
}

/// The tests have neither the sources nor the history that this check needs, so
/// it runs by itself, on this repository as it is.
#[test]
fn copies_are_compared_on_every_merge_request() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let text = std::fs::read_to_string(root.join(".github/workflows/ci.yml"));
    let text = text.expect("cannot read ci.yml");
    assert!(text.lines().any(|line| line == "  pull_request:"));
    // It would make a failed job count as a good one.
    assert!(!text.contains("continue-on-error"));

    let (_, job) = text.split_once("\n  borrowed:\n").expect("no job");
    let job = job
        .lines()
        .take_while(|line| line.is_empty() || line.starts_with("    "));
    let job: Vec<&str> = job.map(str::trim).collect();
    for step in ["- run: cargo xtask borrowed", "fetch-depth: 0"] {
        assert!(job.contains(&step), "{step}");
    }
    every_source_is_cloned(&job);
}

/// The job clones every repository that `BORROWED.md` has a commit of.
fn every_source_is_cloned(job: &[&str]) {
    let clones = job
        .iter()
        .find_map(|line| line.strip_prefix("for repository in "));
    let clones = clones.and_then(|line| line.strip_suffix("; do"));
    let clones: Vec<&str> = clones.expect("no clones").split(' ').collect();
    let inventory = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../BORROWED.md");
    let inventory = std::fs::read_to_string(inventory).expect("cannot read BORROWED.md");
    for folder in folders(&inventory).unwrap() {
        let project = folder.repository.trim_start_matches("oddbench-org/");
        assert!(clones.contains(&project), "{project} is not cloned");
    }
}
