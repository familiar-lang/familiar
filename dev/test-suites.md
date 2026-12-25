# How the test suites work

Background for changing or debugging one of these. What every change must do is in `dev/testing.md`.

## Hostile projects

`tests/fam/attacks.rs` is the hostile-repository suite of Verification in `dev/design.md`. It runs each command in `COMMANDS` on each hostile project, on a new copy of the project each time. After each run it checks that nothing beside the project changed.

- On Linux in CI, the `attacks` job runs each `fam` in a jail, through `scripts/jail.sh`. The jail has no network. It holds nothing of the host's files but the project, `fam` and the three files Docker mounts in `/etc`, and nothing on a disk but the project can be written. It has the memory `scripts/jail.sh` gives it, and `fam` is stopped at `BOUND` in `tests/fam/attacks.rs`.
- A pass in the jail shows that no connection could succeed, not that none was tried. A read or a write outside the project fails in the jail. It fails the test when `fam` reports it.
- To run it in the jail, on Linux with Docker, run the steps of the `attacks` job in `.github/workflows/ci.yml`. The job fails when no test ran or one was ignored, and the jail's test fails without `FAM_JAIL`.
- Without `FAM_JAIL`, as on Windows and in the gate, the same attacks run with no jail. A run past `BOUND` is killed, and fails its test.

## The one format

`src/fmt/properties.rs` holds the four properties of the formatter, and `SOURCES`.

- On each of `SOURCES`, the tests check all four properties, also with many other gaps between its tokens.
- On each problem code's example and corrected example, the tests check all four properties when it has no problem from parsing. A corrected example never has one.
- Any other source a test passes through `fam check` clean is only checked to be in the one format.
- `properties` is built for the `format` fuzz target too, so the product code's lints apply to it, not the allowances `clippy.toml` gives tests.

## The JSON goldens and the schema

- The JSON form has a golden for a problem with a position, one for a problem about a whole file, one for a format problem, and one for each end program in `tests/fam/check.rs`. That of `check_reports_names_and_types_end_to_end` has the problems with `names` and `see`.
- `--json` is rendered from the same fields as the text for people, and has a schema file in the repo: `schemas/check.schema.json` for `check`. `schemars` generates it from the report types, so their doc comments are its descriptions. A unit test compares the file with the generated schema. Another validates real output against the file with `jsonschema`.

## Mutants

A mutant is the code with one small change, such as `<` to `<=`, a `match` arm deleted or a function's body replaced with a fixed value. CI's `mutants` job makes them with cargo-mutants.

- CI splits the job into parts that run side by side and take the mutants in turn. A part with no mutant to run passes. `scripts/ship.sh` names each part, so change it too when their number changes.
- A mutant whose tests run past the time limit is listed as a timeout, and counts as caught. Nearly always it never ends. One that is only slow counts too.
- cargo-mutants changes nothing in a method named `new`.
- A PR that changes only tests, or only a function's signature, runs no mutants.
- A line in `.cargo/mutants.toml` that no longer matches anything goes unseen.

## Fuzz targets

They live in `fuzz/`, with their own lock file, and run with cargo-fuzz on a nightly toolchain pinned in the CI workflow as `FUZZ_TOOLCHAIN`. Run one with `cargo +<that toolchain> fuzz run <target>`.

- `source` runs its bytes as one source through all that `fam check` does with one. It asserts that the syntax tree is sound.
- `format` runs one of `SOURCES`, with other gaps between its tokens, through the parser and the formatter. It asserts the four properties of the formatter.
- `check` builds a source from whole lines, so that most short ones have no problem from parsing, and runs the checker on it. When `fam fmt` would write the source's formatted text, it runs the checker on that too. It asserts that each syntax tree is sound, that the formatted text has no problem from parsing, and that the checker finds the same problems in both texts, in the same order. It compares their codes and their words, since formatting moves the places.

## Tests that need a certain setup

Some tests make a file link, take away read or write access to a file or a folder, or give a file another group.

- On Windows a file link needs Developer Mode or an elevated shell. Without either, on a run where `CI` isn't set, a test that needs a file link prints why and skips its link cases, as Cargo's own tests do. `cargo test -- --show-output` shows the lines. CI sets `CI`, so there every link test runs.
- On Linux the tests that take away access or give another group need a user that isn't root and is in a second group, such as with `--group-add` in Docker. Tests that give a file an access list need a temporary folder on a file system that keeps them, such as ext4.
- Any other test that needs one of these fails without it, and says why.
