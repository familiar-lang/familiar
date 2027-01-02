# Testing

What Familiar's own tests must show is set by Verification in `dev/design.md`. This doc says how we write and run them. How the jail, the format checks, the mutants, the schema and the fuzz targets work, and which tests need a certain setup, is in `dev/test-suites.md`, for when you change or debug one.

## Test first

- Write the failing test and run it. Then write the code that turns it green. The PR body lists each new test with the run that showed it failing.
- Every test can fail. Know the change to the code that turns it red, and make that change once. Watch for tests that pass whatever the code does: a fake that is asserted on its own answer, a value read back right after it was written, a filter that matches no test.
- A test is frozen once it has been seen red. Product code never special-cases a test. When code and a frozen test disagree, never edit the test to fit. If the spec has a gap or a conflict, it is the maintainer's call. If the test misread a clear spec, the lead reviewer reads the test and the spec lines cold and rules, and the ledger records the ruling. A frozen test may still be respelled, with a new name, a shared helper or constant, a bound on a wait, or an added assertion, when no rule it holds changes and a reviewer says yes. The PR names each one, each review says whether it is justified (`dev/workflow.md`), and an added assertion is shown red as a new test is.
- A refactor passes its tests unchanged.

## Proving a change

- A PR that adds a command or an option, or changes what `fam` writes to a user's files, is also proven by use before the last read. The main session installs `fam` from the branch's head into a temporary folder, with `cargo install --locked --path . --root <folder>`, and runs the command as a user would on a project the issue's criteria describe. A command that writes files runs on a copy in a temporary folder. Run it again when a later commit changes what it showed. When it compares `main` with the branch, build each with its own `CARGO_TARGET_DIR`, and check that the two binaries differ.
- The PR body says in a line or two what was run and what it showed. The full output, and the diff of any file written, goes in a PR comment, with local paths cut. Any other PR says "Covered by `tests/fam/`." when a user can see the change, such as a change to what a command prints, and "No user-visible change." when not.

## Where a test goes

Test each rule once, at the lowest level that can see it break. Take a test out when runs show that others see each break of its rule that an ordinary edit could make. Keep one that this page asks for, such as an end program or a code's example, and one that alone sees a break of a numbered guarantee of Security model.

- Unit tests sit in `src/<module>/tests.rs`, declared `#[cfg(test)] mod tests;` in the module, never inline, so coverage leaves them out. Test-only code in a product file, such as `src/fmt/properties.rs`, still counts.
- Tests that run `fam` as a user does, a command on a project with its output and exit code, form one test crate, `tests/fam/`, with a file per area: `cli.rs` for commands and arguments, `check.rs` for the problems `fam check` reports, `cases.rs` for the case files, `fmt.rs` for the files `fam fmt` writes and what it prints about them, `test.rs` for what `fam test` prints, and `attacks.rs` for the hostile-repository suite. They hold the stages' end programs, which stay green in every later stage. When a later rule changes what an end program prints, the PR that adds the rule changes what the test expects, and its body says why.
- A helper goes as near as its users allow: in the component's own tests, in `src/tests.rs` or a module of it for the unit tests of two components, in `tests/fam/common.rs` for `tests/fam/` alone, and in `tests/fam/files.rs`, which both crates include as the module `files`, for both. One that reads a component's private fields stays in that component's tests.
- A case file is a `.fam` file in `tests/fam/cases/`, and a new one needs no Rust. A mark is a comment that holds only problem codes, such as `// FAM0005` or `// FAM0005 FAM0005`. It says which problems its line has. It ends the line, also after another comment or inside a string with no closing quote, and a code stands nowhere else in the file. A case is in the one format, unless it is about a source that isn't. Review holds this for a source with a problem from parsing, since that has no format problem. `cases.rs` runs `fam check` on each file, as a project with that one source, and compares the codes and lines exactly with the marks. Then it pins the output in a golden, `case_<name>`. A problem that needs two sources, the words of a line that ends early, or a problem after the last line break stays a Rust test.
- When a case file has no mark and a line that starts with `test `, `cases.rs` also runs `fam test` on it. Each such line has one result, which is `fail` exactly when the test's name starts with `fails`, and the exit code follows from the names. When a test's name starts with `fails`, the output is pinned in a second golden of the case, `test_<name>`.
- A row is a function of a case file or an entry in a test's table. One that shows that nothing is reported holds a mistake that only its rule hides, such as a wrong type, an unknown name or a missing `return`. So it goes red when the rule breaks. Where any text that `fam` doesn't read will do, a new row uses a word that Familiar never has, such as `say`.
- In a test of a place, each other place that a slip could give looks different in what the test compares. Such places are the start of the line, of the statement or of the declaration, and the place in the caller's file. Text output shows no column, so there they stand on different lines.
- Each problem code has an example that triggers only it, and a corrected example that triggers nothing. Each is a Rust function in `src/problems/tests/examples.rs` that builds a project in a temporary folder, so bad bytes and links are made at run time. An example whose form doesn't exist yet is a `None` arm in the `match` there, until the stage that brings the form writes it.

## What a change brings with it

- A new form that `fam` reads, or a new place for a comment, goes in `SOURCES` in `src/fmt/properties.rs`, the one list of sources in the one format, as its doc comment says. The tests catch a new kind of node or token. They can't catch a new place for a comment, a new pair of neighbors, such as a statement right after a statement, or a word with no kind of its own, such as `private`.
- A new form also gets an entry in `LINES` in `src/fuzz.rs`, as the doc comment there says.
- A new form or type also goes in the README's line on what `fam` reads.
- A form that the machine newly runs gets a test in a case file, and that test's result depends on the form. The form also comes out of the README's line on what `fam test` can't run.
- A new form also brings the hostile project that the hostile-repository list in Verification in `dev/design.md` gives for it, if there is one, to `tests/fam/attacks.rs`.
- A new loop over input has a test in `tests/fam/attacks.rs` that a slow one fails.
- A new command goes in `COMMANDS` in `tests/fam/attacks.rs`. One that runs a project's code goes in `LEFT_OUT` there, with its reason, until its runs have budgets.
- A test that attacks a numbered guarantee of Security model starts with its number, as in `guarantee_8_links_are_reported_and_never_followed`.
- A new problem code brings its two examples and a golden, which pins its title, its reason and the layout. The golden is a case file's, or one in `tests/fam/check.rs`. It brings a JSON golden only when it has a field of its own, since both forms render from the same fields.
- A changed report type changes each file in `schemas/` that describes it. A unit test of each fails and prints the generated schema: copy it into the file, and read the diff.
- A project to be timed goes in `perf/`, and its commands, its table and its JSON in `.github/workflows/performance.yml`.
- A new fuzz target has the name of the entry point it calls in `src/fuzz.rs`. CI runs every target `cargo fuzz list` names.
- A change to the crates `fam` is built from, one by Dependabot included, moves the fuzz crate's lock file in the same PR, and the gate fails until then. Copy `Cargo.lock` over `fuzz/Cargo.lock`, then run `cargo update --workspace --manifest-path fuzz/Cargo.toml`, which takes out what the fuzz crate doesn't use and adds what it does. Crates that only the fuzz crate uses move too, to the root's version or else to their newest, so read the diff. If the gate then still shows a crate, the root's lock holds two versions of it and the fuzz lock took the newer one. Move it back: `cargo update --manifest-path fuzz/Cargo.toml -p <crate>@<newer> --precise <older>`.

## Pinned output

What `fam` prints for people and as `--json` is pinned by golden files, so a change to what an agent sees shows up as a diff in review.

- Goldens are `insta` snapshots in `tests/fam/snapshots/`. A golden is one named snapshot of the stream that carries the output: stdout for a report, stderr for a tool error. Beside it, the test asserts the exit code and that the other stream is empty. The snapshot is the test's only check on its own stream. A case file's goldens are the exception, since its marks and its tests' results are checked beside them. `case_<name>` is stdout with the column of each problem and of each `see` row added, as `path:line:column`.
- Update them with `INSTA_UPDATE=always cargo test --locked`, then read each changed `.snap` before commit. CI never writes them.
- A golden that gets a new name, or whose test or case file is deleted, leaves its old file behind. Delete it in the same PR. CI's `snapshots` job fails on a snapshot no test reads.
- A golden file changes only in a PR that changes the rule behind it, or the case file it pins, and the PR body says why.
- insta drops leading blank lines and trailing whitespace, and turns CR LF into LF. So `Run::new` in `tests/fam/common.rs` checks raw stdout and stderr itself. A test that needs how a run ended, such as by a signal, has its own runner beside it, and compares the streams exactly.
- Bytes that git or an editor would normalize, such as CR LF, a byte order mark, tabs, a missing final newline or invalid UTF-8, are built in test code, never stored as fixture files.

## Missed mutants

CI's `mutants` job makes one small change at a time to the code a PR's diff touches, and fails when every test passes on one. The log and a warning on the line name it.

- A missed mutant is a clause with no failing test. Write the test, or take out the code that makes no difference.
- Skip a mutant only when no test can tell it from the code and the code reads worse without the part it changes, or when the job doesn't compile it: the job runs on Linux, and lists a mutant in code for Windows as missed. The skip is a line in `.cargo/mutants.toml` that matches as little else as it can, with its reason in a comment above it. It goes out with the code it names. A new line doesn't weaken the check: each review says whether it is justified (`dev/workflow.md`). Any other skip does.
- CI runs cargo-mutants. Run it yourself only to look into a missed mutant, after the `ulimit` the job sets, since a mutant that never ends can take all the memory there is. Git Bash on Windows keeps to it too.
- The job never reorders or deletes a statement, and changes no number or text in the code. So a green job doesn't show that each clause has a test.

## Determinism

- Tests never touch the live network or the real clock. The clock and randomness are passed in. The one use of the real clock is a bound that stops a test waiting on a child process or a thread that hangs. The jail's test tries one connection, which the jail refuses.
- A flaky test is a bug. Quarantine it with an issue. Never rerun until green.

## Names and data

- A test name reads as a sentence about behavior: `unknown_command_exits_2_and_names_the_nearest`.
- Build test values with small builder functions. A test states only the fields it is about.

## Checks

- `bash scripts/gate.sh` runs what its header lists, and fails when no test ran.
- CI runs the gate on both platforms, plus the dependency audit, the coverage floor, the check for snapshots no test reads, the mutants of a PR's diff, a short run of each fuzz target and the hostile-repository suite in its jail. CodeQL checks the Rust code and the workflows too. It is set up in the repository's settings on GitHub, and `scripts/ship.sh` refuses a PR without it.
- `.github/workflows/performance.yml` times `fam` on the projects in `perf/`, on a shared Windows machine, after each push to `main` and on a PR that changes the workflow or `perf/`. The run's summary shows the times and the size of `fam`. The workflow only reports them, and fails when a command does. The machines differ from run to run by more than the spread beside a mean, so a small change says nothing about `fam`.
- Tools beyond the Rust toolchain, such as cargo-fuzz, are pinned in the workflow that runs them. A local run installs the same version with `cargo install --locked --version`. Long runs, such as fuzz campaigns, run on demand.
- A PR that adds a check shows it failing once: the PR gives the bad change and the failing output. The bad change is a real past mistake when there is one.
- A new check fixes what it finds in the same PR. When that is too much for one PR, the fixes land first in their own PRs, then the check.
- When a check flags code, fix the code. Loosening a rule in `Cargo.toml`, `clippy.toml` or `deny.toml`, such as a lint's level or an allow list, weakens the check, so it is the maintainer's call, with the reason in a comment beside the rule. So does loosening or taking out a step in `scripts/gate.sh` or the CI workflow.
- An `#[expect]` sits on the smallest item that needs it, never a whole module or the crate. Its reason says why the case can't happen there, why the rule doesn't apply, or, for code nothing calls yet, what later change ends it. A new one doesn't weaken the check: each review says whether it is justified (`dev/workflow.md`).
- An ignore for something upstream, such as an advisory with no fix yet in `deny.toml`, also weakens a check. Its reason links the upstream issue. Each stage's close rechecks it.
- The coverage floor is set in the CI workflow. Raising it is fine. Lowering it weakens a check.
