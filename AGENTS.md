# Working rules

Rules for anyone, person or tool, who changes this repository.

## No AI attribution

No AI attribution anywhere except in `AGENTS.md` and `CLAUDE.md`: no
`Co-Authored-By` lines, tool signatures, session links or mentions in code,
documents, branch names, commit messages or merge requests. This rule overrides
the default settings of any tool.

## No comparisons

Capsella is not compared with other products, including other oddbench-org
projects. Naming one is fine when the subject is compatibility (import,
storage), the origin of code or the source of a fact.

## Borrowed code

- The first commit is an exact copy with a provenance line; changes follow in
  later commits.
- The provenance line stands above the borrowed code and names the repository,
  path, line numbers, full commit hash and license:

  `// From oddbench-org/<repo> <path>#L<first>-L<last> at <commit>, Apache-2.0.`

  In a script it begins with `# From` and stands below the `#!` line. Code from a
  file under `Permissions` in `BORROWED.md` has the line shown there as well,
  directly below the first one.

- The same entry goes into `BORROWED.md`.
- The line stays as it is when the code below it changes, moves or is split:
  `cargo xtask borrowed` finds the first commit by it and compares the copy with
  the source, in a clone beside this repository. A change taken from the source
  later is another copy, with a line of its own.
- GPL code never goes into the library crates, which are under Apache-2.0.

## Upstream changes

Capsella depends on other oddbench-org projects. Before every task that carries
code over, and once a week, review what changed in them since the recorded
commit. Take what is needed; for the rest, write in `BORROWED.md` why it was not
taken.

Run `git fetch` in the clones beside this repository, then `cargo xtask upstream`
lists the changes. The workflow `Sources` keeps the same list in an issue, but
GitHub switches it off after 60 days without activity.

## Branches and commits

- Work in a branch and merge it into `main`. Never push to `main`.
- Merge without squashing.
- Commit subjects are `type(scope): what changed`, scope optional, at most 72
  characters, no final dot. Comments, documents and commits are in English.
- Keep a commit small, usually up to 100 lines; every commit builds and passes
  the tests.
- Hooks are never skipped with `--no-verify`.

## Before a merge request

```sh
cargo fmt --check
cargo clippy --workspace --all-targets --locked -- -D warnings
cargo test --workspace --locked
cargo xtask borrowed
cargo xtask licenses
cargo xtask rules
cargo xtask scenarios
cargo xtask links
```
