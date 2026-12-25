# Scenarios

What Capsella does, told as scenarios, each carried out by at least one test.
`cargo xtask scenarios` compares this document with the tests and fails when
they disagree.

## Format

A scenario is a level three heading with its name in snake_case, followed by
its Given, When and Then:

    ### wrong_password_is_rejected

    Given a vault,
    when it is opened with a wrong password,
    then it stays closed.

The test that carries it out has the name in a comment line of its own above it:

    // scenario: wrong_password_is_rejected
    #[test]
    fn wrong_password_is_rejected() {}

Several tests may carry the same scenario. A scenario whose tests are all
ignored is listed as not carried out.

## Registry
