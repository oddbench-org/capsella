//! The CI workflow, read line by line: no YAML parser is among the dependencies.

use std::path::Path;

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
