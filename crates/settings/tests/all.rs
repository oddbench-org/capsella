//! The list of settings against the design.

use std::collections::BTreeSet;

use capsella_settings::{Level, all};

#[test]
fn counts_from_the_design() {
    let count = |level| all().iter().filter(|s| s.level == level).count();
    assert_eq!(count(Level::Main), 9);
    assert_eq!(count(Level::More), 12);
    assert_eq!(count(Level::CommandLineOnly), 3);

    let ids: BTreeSet<_> = all().iter().map(|s| s.id).collect();
    assert_eq!(ids.len(), 24, "every id is used once");
}
