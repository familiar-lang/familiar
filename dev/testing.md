# Testing

What Familiar's own tests must show is set by Verification in `dev/design.md`. This doc says how we write and run them.

## Test first

- Write the failing test and run it. Then write the code that turns it green. The PR body lists each new test with the run that showed it failing.
- Every test can fail. Know the change to the code that turns it red, and make that change once. Watch for tests that pass whatever the code does: a fake that is asserted on its own answer, a value read back right after it was written, a filter that matches no test.
- A test is frozen once it has been seen red. Product code never special-cases a test. When code and a frozen test disagree, never edit the test to fit. If the spec has a gap or a conflict, it is the maintainer's call. If the test misread a clear spec, the lead reviewer reads the test and the spec lines cold and rules, and the ledger records the ruling. A frozen test may still be respelled, with a new name, a shared helper or constant, a bound on a wait, or an added assertion, when no rule it holds changes and a reviewer says yes. The PR names each one, each review says whether it is justified (`dev/workflow.md`), and an added assertion is shown red as a new test is.
- A refactor passes its tests unchanged.

## Proving a change

- A PR that adds a command or an option, or changes what `fam` writes to a user's files, is also proven by use before the last read. The main session installs `fam` from the branch's head into a temporary folder, with `cargo install --locked --path . --root <folder>`, and runs the command as a user would on a project the issue's criteria describe. A command that writes files runs on a copy in a temporary folder. Run it again when a later commit changes what it showed. When it compares `main` with the branch, build each with its own `CARGO_TARGET_DIR`, and check that the two binaries differ.
- The PR body says in a line or two what was run and what it showed. The full output, and the diff of any file written, goes in a PR comment, with local paths cut. Any other PR says "Covered by `tests/fam/`." when a user can see the change, such as a change to what a command prints, and "No user-visible change." when not.

## Where a test goes

Test each rule once, at the lowest level that can see it break.

- Unit tests sit in `src/<module>/tests.rs`, declared `#[cfg(test)] mod tests;` in the module, never inline, so coverage leaves them out. Test-only code in a product file, such as `src/fmt/properties.rs`, still counts. Their shared builders sit in `src/tests.rs`, declared the same way in `src/lib.rs`.
- Tests that run `fam` as a user does, a command on a project with its output and exit code, form one test crate, `tests/fam/`: `main.rs`, the runner and builders in `common.rs`, and a file per area: `cli.rs` for commands and arguments, `check.rs` for the problems `fam check` reports, `cases.rs` for the case files, `fmt.rs` for the files `fam fmt` writes and what it prints about them, and `attacks.rs` for the hostile-repository suite. They hold the stages' end programs, which stay green in every later stage. When a later rule changes what an end program prints, the PR that adds the rule changes what the test expects, and its body says why.
- A case file is a `.fam` file in `tests/fam/cases/`, and a new one needs no Rust. A mark is a comment that holds only problem codes, such as `// FAM0005` or `// FAM0005 FAM0005`. It says which problems its line has. It ends the line, also after another comment or inside a string with no closing quote, and a code stands nowhere else in the file. A case is in the one format, unless it is about a source that isn't. Review holds this for a source with a problem from parsing, since that has no format problem. `cases.rs` runs `fam check` on each file, as a project with that one source, and compares the codes and lines exactly with the marks. Then it pins the output in a golden, `case_<name>` (see Pinned output). A problem that needs two sources, the words of a line that ends early, or a problem after the last line break stays a Rust test.
- Each problem code has an example that triggers only it, and a corrected example that triggers nothing. Each is a Rust function in `src/problems/tests/examples.rs` that builds a project in a temporary folder, so bad bytes and links are made at run time. Two exhaustive `match`es on the code pick them. The tests run the check on each and compare its codes exactly.
- An example whose form doesn't exist yet is a `None` arm in its `match`, until the stage that brings the form writes it.
- Fuzz targets live in `fuzz/` and run with cargo-fuzz on a nightly toolchain pinned in the CI workflow as `FUZZ_TOOLCHAIN`. Their entry points are in `src/fuzz.rs`, and each target has the name of the one it calls. CI runs every target `cargo fuzz list` names, so a new target needs no change there. Run one with `cargo +<that toolchain> fuzz run <target>`. `fuzz/` has its own lock file: when the root's dependencies change, refresh it with `cargo update --workspace --manifest-path fuzz/Cargo.toml`. The `deny` job fails while it is stale.

## Hostile projects

`tests/fam/attacks.rs` is the hostile-repository suite of Verification in `dev/design.md`.

- It runs each command in `COMMANDS` on each hostile project, on a new copy of the project each time. After each run it checks that nothing beside the project changed.
- A test that attacks a numbered guarantee of Security model starts with its number, as in `guarantee_8_links_are_reported_and_never_followed`.
- On Linux in CI, the `attacks` job runs each `fam` in a jail, through `scripts/jail.sh`. The jail has no network. It holds nothing of the host's files but the project, `fam` and the three files Docker mounts in `/etc`, and nothing on a disk but the project can be written. It has the memory `scripts/jail.sh` gives it, and `fam` is stopped at `BOUND` in `tests/fam/attacks.rs`.
- A pass in the jail shows that no connection could succeed, not that none was tried. A read or a write outside the project fails in the jail. It fails the test when `fam` reports it.
- To run it in the jail, on Linux with Docker, run the steps of the `attacks` job in `.github/workflows/ci.yml`. The job fails when no test ran or one was ignored, and the jail's test fails without `FAM_JAIL`.
- Without `FAM_JAIL`, as on Windows and in the gate, the same attacks run with no jail. A run past `BOUND` is killed, and fails its test.
- A change that adds a command adds it to `COMMANDS`.
- A change that reads a new form adds the hostile project that the hostile-repository list in Verification in `dev/design.md` gives for it, if there is one.
- A command that runs a project's code joins once its runs have budgets. The change that adds the first such command also adds a list of the commands left out, each with its reason.

## The one format

`src/fmt/properties.rs` holds the four properties of the formatter, and `SOURCES`, the one list of sources in the one format.

- On each of `SOURCES`, the tests and the `format` fuzz target check all four properties, also with many other gaps between its tokens.
- On each problem code's example and corrected example, the tests check all four properties when it has no problem from parsing. A corrected example never has one.
- Any other source a test passes through `fam check` clean is only checked to be in the one format.
- `properties` is built for the fuzz target too, so the product code's lints apply to it, not the allowances `clippy.toml` gives tests.
- A change that reads a new form, or a new place for a comment, adds it to `SOURCES`, as the doc comment on `SOURCES` says. The tests catch a new kind of node or token. They can't catch a new place for a comment, a new pair of neighbors, such as a statement right after a statement, or a word with no kind of its own, such as `private`.

## Pinned output

What `fam` prints for people and as `--json` is pinned by golden files, so a change to what an agent sees shows up as a diff in review.

- Goldens are `insta` snapshots in `tests/fam/snapshots/`. A golden is one named snapshot of the stream that carries the output: stdout for a report, stderr for a tool error. Beside it, the test asserts the exit code and that the other stream is empty. The snapshot is the test's only check on its own stream. A case file's golden is the exception. It is stdout with the column of each problem and of each `see` row added, as `path:line:column`, and the marks are checked beside it.
- Update them with `INSTA_UPDATE=always cargo test --locked`, then read each changed `.snap` before commit. CI never writes them.
- A golden that gets a new name, or whose test or case file is deleted, leaves its old file behind. Delete it in the same PR. CI's `snapshots` job fails on a snapshot no test reads.
- insta turns CR LF into LF, drops leading blank lines and drops all trailing whitespace. So `Run::new` in `tests/fam/common.rs` checks raw stdout and stderr itself, as its doc comment says. A test that needs how a run ended, such as by a signal, has its own runner beside it, and compares the streams exactly.
- A golden file changes only in a PR that changes the rule behind it, or the case file it pins, and the PR body says why.
- Each problem code that `fam` reports has a golden, which pins its title, its reason and the layout. It is a case file's, or one in `tests/fam/check.rs`. The JSON form has a golden for a problem with a position, one for a problem about a whole file, one for a format problem, one for a problem with `names` and `see`, and one for the report `check_reads_a_project_end_to_end` gives. A new code adds no JSON golden unless it brings a field of its own, since both forms render from the same fields.
- `--json` is rendered from the same fields as the text for people, and has a schema file in the repo: `schemas/check.schema.json` for `check`. `schemars` generates it from the report types, so their doc comments are its descriptions.
- A unit test fails when the schema file differs from the generated schema, and prints the generated schema. Copy that into the file and read the diff in review, as for a golden. Another unit test validates real output against the file with `jsonschema`.
- Bytes that git or an editor would normalize, such as CR LF, a byte order mark, tabs, a missing final newline or invalid UTF-8, are built in test code, never stored as fixture files.

## Mutants

A mutant is the code with one small change, such as `<` to `<=`, a `match` arm deleted or a function's body replaced with a fixed value. CI's `mutants` job uses cargo-mutants to run the tests on each mutant that overlaps a PR's diff. It fails when one is missed, which means that every test passed on it. The log names it, and so does a warning on its line.

- A missed mutant is a clause with no failing test. Write the test, or take out the code that makes no difference.
- A mutant whose tests run past the time limit is listed as a timeout, and counts as caught. Nearly always it never ends. One that is only slow counts too.
- Skip a mutant only when no test can tell it from the code and the code reads worse without the part it changes, or when the job doesn't compile it. The job runs on Linux, and lists a mutant in code for Windows as missed. The skip is a line in `.cargo/mutants.toml` that matches as little else as it can, with its reason in a comment above it. A line that no longer matches anything goes unseen, so it goes out with the code it names. A new line doesn't weaken the check: each review says whether it is justified (`dev/workflow.md`). Any other skip does.
- cargo-mutants never reorders or deletes a statement, so a clause about the order of steps stays with review. It also changes no number or text in the code, and nothing in a method named `new`.
- The job sees only code that the diff touches, so a PR that changes only tests, or only a function's signature, runs no mutants.
- Run cargo-mutants yourself only after the `ulimit` the job sets, since a mutant that never ends can take all the memory there is. Git Bash on Windows keeps to it too.

## Determinism

- Tests never touch the live network or the real clock. The clock and randomness are passed in.
- A bound that stops a test waiting on a child process or a thread that hangs is the one use of the real clock.
- The jail's test tries one connection, which the jail refuses.
- A flaky test is a bug. Quarantine it with an issue. Never rerun until green.

## Names and data

- A test name reads as a sentence about behavior: `unknown_command_exits_2_and_names_the_nearest`.
- Build test values with small builder functions. A test states only the fields it is about.

## Checks

- `bash scripts/gate.sh` runs format, lint on the code for both systems, tests and the text checks, and fails when no test ran.
- Some tests make a file link, take away read or write access to a file or a folder, or give a file another group. On Windows a file link needs Developer Mode or an elevated shell. Without either, on a run where `CI` isn't set, a test that needs a file link prints why and skips its link cases, as Cargo's own tests do. `cargo test -- --show-output` shows the lines. CI sets `CI`, so there every link test runs. On Linux the tests that take away access or give another group need a user that isn't root and is in a second group, such as with `--group-add` in Docker. Tests that give a file an access list need a temporary folder on a file system that keeps them, such as ext4. Any other test that needs one of these fails without it, and says why.
- CI runs the gate on both platforms, plus the dependency audit, the coverage floor, the check for snapshots no test reads, the mutants of a PR's diff, a short run of each fuzz target and the hostile-repository suite in its jail, in the `attacks` job. CodeQL checks the Rust code and the workflows too. It is set up in the repository's settings on GitHub, and `scripts/ship.sh` waits for it.
- Long runs, such as fuzz campaigns, run on demand.
- Tools beyond the Rust toolchain, such as cargo-fuzz, are pinned in the CI workflow. A local run installs the same version with `cargo install --locked --version`.
- A PR that adds a check shows it failing once: the PR gives the bad change and the failing output. The bad change is a real past mistake when there is one.
- A new check fixes what it finds in the same PR. When that is too much for one PR, the fixes land first in their own PRs, then the check.
- When a check flags code, fix the code. Loosening a rule in `Cargo.toml`, `clippy.toml` or `deny.toml`, such as a lint's level or an allow list, weakens the check, so it is the maintainer's call, with the reason in a comment beside the rule. So does loosening or taking out a step in `scripts/gate.sh` or the CI workflow.
- An `#[expect]` sits on the smallest item that needs it, never a whole module or the crate. Its reason says why the case can't happen there, why the rule doesn't apply, or, for code nothing calls yet, what later change ends it. A new one doesn't weaken the check: each review says whether it is justified (`dev/workflow.md`).
- An ignore for something upstream, such as an advisory with no fix yet in `deny.toml`, also weakens a check. Its reason links the upstream issue. Each stage's close rechecks it.
- The coverage floor is set in the CI workflow. Raising it is fine. Lowering it weakens a check.
