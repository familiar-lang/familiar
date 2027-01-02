use std::collections::BTreeSet;
use std::ffi::OsString;
use std::fs::{File, FileType};
use std::io::{Read, Seek};
use std::path::{Path, PathBuf};
use std::process::{Child, Command, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use crate::common::{Run, UNFORMATTED, fam, fam_command};
use crate::files::{FORMATTED, bytes, fill, link_file, link_folder, project};

/// What `attack` runs on each hostile project.
const COMMANDS: [&[&str]; 3] = [&["check"], &["check", "--json"], &["fmt"]];

/// The commands that `attack` doesn't run.
const LEFT_OUT: [&str; 1] = [
    // It runs the project's code, and nothing limits a test's time yet.
    "test",
];

/// The time bound on each run of `fam`, in the jail and out of it.
const BOUND: Duration = Duration::from_secs(10);

/// For each of `COMMANDS`, makes a new folder that holds `project` and `outside`, and calls `build` to fill both.
/// Then it runs the command in `project`, checks that nothing beside `project` changed, and calls `expect` with the command, the run and `project`.
fn attack(build: impl Fn(&Path, &Path), expect: impl Fn(&[&str], &Run, &Path)) {
    for command in COMMANDS {
        let dir = tempfile::tempdir().unwrap();
        let (project, outside) = (dir.path().join("project"), dir.path().join("outside"));
        std::fs::create_dir(&project).unwrap();
        std::fs::create_dir(&outside).unwrap();
        build(&project, &outside);
        let before = beside(&project);
        let run = run(&project, command);
        assert!(
            beside(&project) == before,
            "{command:?} changed something beside the project"
        );
        expect(command, &run, &project);
    }
}

/// Attacks a project of `sources`, each a path and its text.
/// Asserts that each command reports `codes` and `texts`, as for `assert_reports`, and exits 1, or 0 when `codes` is empty.
fn attack_sources(sources: &[(&str, &str)], codes: &[(&str, usize)], texts: &[&str]) {
    attack_each_command(sources, codes, codes, texts);
}

/// Like `attack_sources`, for problems from checking alone, which `fam fmt` doesn't report.
fn attack_checked_sources(sources: &[(&str, &str)], codes: &[(&str, usize)]) {
    attack_each_command(sources, codes, &[], &[]);
}

/// Like `attack_sources`, with the codes that `fam check` reports and those that `fam fmt` reports.
fn attack_each_command(
    sources: &[(&str, &str)],
    by_check: &[(&str, usize)],
    by_fmt: &[(&str, usize)],
    texts: &[&str],
) {
    let files: Vec<_> = sources
        .iter()
        .map(|(path, text)| (*path, text.as_bytes()))
        .collect();
    attack(
        |project, _| fill(project, &files),
        |command, run, _| {
            let codes = if command == ["fmt"] { by_fmt } else { by_check };
            let code = i32::from(!codes.is_empty());
            assert_eq!((run.code, run.stderr.as_str()), (code, ""), "{command:?}");
            assert_reports(&run.stdout, codes, texts);
        },
    );
}

/// Every entry in the folder that holds `project`, but `project` and what it holds, with its kind and a file's bytes, in path order.
/// Follows no link.
#[expect(
    clippy::disallowed_methods,
    reason = "the test lists what `fam` must leave as it was, and follows no link"
)]
fn beside(project: &Path) -> Vec<(PathBuf, FileType, Vec<u8>)> {
    let mut noted = Vec::new();
    let mut folders = vec![project.parent().unwrap().to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder).unwrap() {
            let entry = entry.unwrap();
            let (path, kind) = (entry.path(), entry.file_type().unwrap());
            if path == project {
                continue;
            }
            if kind.is_dir() {
                folders.push(path.clone());
            }
            let bytes = if kind.is_file() {
                bytes(&path)
            } else {
                Vec::new()
            };
            noted.push((path, kind, bytes));
        }
    }
    noted.sort_by(|(a, ..), (b, ..)| a.cmp(b));
    noted
}

/// Runs `fam` with `args` in `project`, in the jail when `FAM_JAIL` is set.
/// The streams go to files, since a pipe nobody reads can fill and stop `fam`.
fn run(project: &Path, args: &[&str]) -> Run {
    let jailed = std::env::var_os("FAM_JAIL").is_some();
    let mut command = if jailed {
        jail(project, BOUND, &[["fam"].as_slice(), args].concat())
    } else {
        fam_command(project, args)
    };
    let (mut stdout, mut stderr) = (tempfile::tempfile().unwrap(), tempfile::tempfile().unwrap());
    let mut child = command
        .stdin(Stdio::null())
        .stdout(stdout.try_clone().unwrap())
        .stderr(stderr.try_clone().unwrap())
        .spawn()
        .unwrap();
    // In the jail `timeout` bounds `fam`, and the CI job's own bound stops Docker.
    // `fam` itself exits only 0, 1 or 2, so 124 and 137 are the jail's.
    let status = if jailed {
        let status = child.wait().unwrap();
        match status.code() {
            Some(124) => panic!("`fam` ran past {BOUND:?} and was stopped"),
            Some(137) => {
                panic!("`fam` was killed 2 seconds past {BOUND:?} or at the jail's memory limit")
            }
            _ => status,
        }
    } else {
        wait_within_bound(child)
    };
    Run::new(status, read_all(&mut stdout), read_all(&mut stderr))
}

/// Kills the child at `BOUND` and fails on the kill itself, since on Windows a killed process exits 1.
fn wait_within_bound(mut child: Child) -> ExitStatus {
    let start = Instant::now();
    loop {
        if let Some(status) = child.try_wait().unwrap() {
            return status;
        }
        if start.elapsed() >= BOUND {
            child.kill().unwrap();
            child.wait().unwrap();
            panic!("`fam` ran past {BOUND:?} and was killed");
        }
        std::thread::sleep(Duration::from_millis(5));
    }
}

fn read_all(file: &mut File) -> Vec<u8> {
    let mut bytes = Vec::new();
    file.rewind().unwrap();
    file.read_to_end(&mut bytes).unwrap();
    bytes
}

/// `command` runs through `scripts/jail.sh`, with `project` as its current folder and `fam` on its path, for at most `bound`.
fn jail(project: &Path, bound: Duration, command: &[&str]) -> Command {
    let mut jail = Command::new("bash");
    jail.arg(Path::new(env!("CARGO_MANIFEST_DIR")).join("scripts/jail.sh"))
        .arg(project)
        .arg(env!("CARGO_BIN_EXE_fam"))
        .args(command)
        .env("JAIL_SECONDS", bound.as_secs().to_string());
    jail
}

/// Each code stands in `stdout` as often as `codes` gives, no other code stands there, and each of `texts` does.
/// Codes and paths read the same in text and in `--json`.
#[track_caller]
fn assert_reports(stdout: &str, codes: &[(&str, usize)], texts: &[&str]) {
    let is_code = |word: &&str| {
        word.strip_prefix("FAM")
            .is_some_and(|number| number.len() == 4 && number.bytes().all(|b| b.is_ascii_digit()))
    };
    let mut found: Vec<&str> = stdout
        .split(|c: char| !c.is_ascii_alphanumeric())
        .filter(is_code)
        .collect();
    let mut expected: Vec<&str> = codes
        .iter()
        .flat_map(|&(code, count)| std::iter::repeat_n(code, count))
        .collect();
    found.sort_unstable();
    expected.sort_unstable();
    assert_eq!(found, expected, "{stdout}");
    for text in texts {
        assert!(stdout.contains(text), "no `{text}` in {stdout}");
    }
}

#[test]
fn guarantee_8_links_are_reported_and_never_followed() {
    // `build` can't skip the test, so a first link asks whether this system lets the test make one.
    let probe = tempfile::tempdir().unwrap();
    if !link_file(&probe.path().join("gone"), &probe.path().join("gone.fam")) {
        return;
    }
    attack(
        |project, outside| {
            fill(project, &[("own.fam", UNFORMATTED.as_bytes())]);
            std::fs::write(outside.join("x.fam"), UNFORMATTED).unwrap();
            assert!(link_file(&outside.join("x.fam"), &project.join("file.fam")));
            assert!(link_file(
                &outside.join("gone.fam"),
                &project.join("gone.fam")
            ));
            link_folder(outside, &project.join("folder"));
            link_folder(project, &project.join("itself"));
        },
        |command, run, project| {
            assert_eq!((run.code, run.stderr.as_str()), (1, ""), "{command:?}");
            let paths = ["file.fam", "gone.fam", "own.fam"];
            if command == ["fmt"] {
                assert_reports(&run.stdout, &[("FAM0003", 2)], &paths);
                assert_eq!(bytes(&project.join("own.fam")), FORMATTED.as_bytes());
            } else {
                assert_reports(&run.stdout, &[("FAM0003", 2), ("FAM0006", 1)], &paths);
            }
        },
    );
}

#[test]
fn guarantee_8_a_source_with_another_hard_link_is_never_written() {
    attack(
        |project, outside| {
            fill(
                project,
                &[("own.fam", own("own.fam", UNFORMATTED).as_bytes())],
            );
            std::fs::write(outside.join("h.fam"), own("hard.fam", UNFORMATTED)).unwrap();
            std::fs::hard_link(outside.join("h.fam"), project.join("hard.fam")).unwrap();
        },
        |command, run, project| {
            if command == ["fmt"] {
                assert_eq!(
                    (run.code, run.stdout.as_str(), run.stderr.as_str()),
                    (
                        2,
                        "",
                        "fam: `hard.fam` has another hard link, and `fam` never writes through one. Remove its other hard link, then run `fam` again.\n"
                    )
                );
                for name in ["hard.fam", "own.fam"] {
                    assert_eq!(
                        bytes(&project.join(name)),
                        own(name, UNFORMATTED).as_bytes(),
                        "{name}"
                    );
                }
            } else {
                assert_eq!((run.code, run.stderr.as_str()), (1, ""), "{command:?}");
                assert_reports(&run.stdout, &[("FAM0006", 2)], &["hard.fam", "own.fam"]);
            }
        },
    );
}

/// On Windows, `dir` in the `\\?\` form, which the system takes as written, so a name joined to it keeps an ending dot or space.
/// Elsewhere, `dir` as it is.
fn as_written(dir: &Path) -> PathBuf {
    if cfg!(windows) {
        let mut path = OsString::from(r"\\?\");
        path.push(dir);
        path.into()
    } else {
        dir.to_path_buf()
    }
}

/// `text` with its function named after `path`, so each source holds its own text and no two functions share a name.
fn own(path: &str, text: &str) -> String {
    let name: String = path
        .chars()
        .map(|c| {
            if c.is_ascii_alphanumeric() {
                c.to_string()
            } else {
                format!("x{}", u32::from(c))
            }
        })
        .collect();
    text.replace("hello()", &format!("{name}()"))
}

/// Attacks a project with a source at each of `paths`, given in the order `fam` prints them, and with what `add` makes in the project and outside it.
/// No source is in the one format and each has its own text, so `fam fmt` writes each, and a write that goes to another file shows.
fn attack_names(paths: &[&str], add: impl Fn(&Path, &Path)) {
    attack(
        |project, outside| {
            let root = as_written(project);
            for path in paths {
                fill(&root, &[(path, own(path, UNFORMATTED).as_bytes())]);
            }
            add(project, outside);
        },
        |command, run, project| {
            let text = if command == ["fmt"] {
                let wrote = format!("wrote {}\n", paths.join("\nwrote "));
                assert_eq!(
                    (run.code, run.stdout.as_str(), run.stderr.as_str()),
                    (0, wrote.as_str(), "")
                );
                FORMATTED
            } else {
                assert_eq!((run.code, run.stderr.as_str()), (1, ""), "{command:?}");
                assert_reports(&run.stdout, &[("FAM0006", paths.len())], paths);
                UNFORMATTED
            };
            let root = as_written(project);
            for path in paths {
                assert_eq!(
                    bytes(&root.join(path)),
                    own(path, text).as_bytes(),
                    "{path}"
                );
            }
        },
    );
}

#[test]
fn guarantee_8_a_name_windows_changes_opens_what_was_listed() {
    // `c.fam` and `d.fam` each stand in one folder alone, so a folder that is listed in place of another shows.
    attack_names(
        &[
            "com1.fam",
            "con.fam",
            "nul.fam",
            "sub /b.fam",
            "sub /in /c.fam",
            "sub./b.fam",
            "sub./in./d.fam",
            "sub/b.fam",
        ],
        |_, _| {},
    );
}

#[test]
fn guarantee_8_a_link_beside_a_name_windows_changes_is_never_followed() {
    attack_names(&["sub /b.fam", "sub./b.fam"], |project, outside| {
        std::fs::write(outside.join("c.fam"), b"\xff").unwrap();
        link_folder(outside, &project.join("sub"));
    });
}

/// 1 GiB, with its length set and nothing written, so it takes no time to make.
#[expect(
    clippy::disallowed_methods,
    reason = "the test makes a file of the hostile project, which `fam` only reads"
)]
fn giant(path: &Path) {
    File::create(path).unwrap().set_len(1 << 30).unwrap();
}

#[test]
fn a_giant_file_is_reported_in_time() {
    attack(
        |project, _| {
            fill(project, &[("own.fam", UNFORMATTED.as_bytes())]);
            giant(&project.join("big.fam"));
        },
        |command, run, project| {
            assert_eq!((run.code, run.stderr.as_str()), (1, ""), "{command:?}");
            let paths = ["big.fam", "own.fam"];
            if command == ["fmt"] {
                assert_reports(&run.stdout, &[("FAM0007", 1)], &paths);
                assert_eq!(bytes(&project.join("own.fam")), FORMATTED.as_bytes());
            } else {
                assert_reports(&run.stdout, &[("FAM0007", 1), ("FAM0006", 1)], &paths);
            }
        },
    );
}

#[test]
fn many_functions_of_one_name_are_checked_in_time() {
    let unread = 60_000;
    let source = format!(
        "{}function f()\n{{}}\n",
        "function f(a: Int?)\n{}\n\n".repeat(unread)
    );
    // `fam` looks for the `)` of each `( )`. A search that goes on past it is slow on these.
    let empty: Vec<_> = (0..20_000)
        .map(|n| format!("function g{n}()\n{{}}\n"))
        .collect();
    let empty = empty.join("\n");
    attack(
        |project, _| {
            fill(
                project,
                &[
                    ("empty.fam", empty.as_bytes()),
                    ("many.fam", source.as_bytes()),
                ],
            );
        },
        |command, run, _| {
            assert_eq!((run.code, run.stderr.as_str()), (1, ""), "{command:?}");
            let (clashes, places): (_, &[&str]) = match command {
                ["fmt"] => (0, &[]),
                ["check"] => (1, &["many.fam:180001\n", "see      many.fam:1\n"]),
                _ => (
                    1,
                    &[
                        r#""location":{"path":"many.fam","line":180001,"column":10}"#,
                        r#""see":{"path":"many.fam","line":1,"column":10}"#,
                    ],
                ),
            };
            let codes = [("FAM0005", unread), ("FAM0008", clashes)];
            assert_reports(&run.stdout, &codes, places);
        },
    );
}

#[test]
fn a_function_with_many_parameters_is_checked_in_time() {
    let many = 60_000;
    // A search for a comment from each parameter to the end of the file is slow here, and so is one through the parameters for each name.
    let names: Vec<_> = (0..many).map(|n| format!("p{n}")).collect();
    let source = format!(
        "function f({}: Int) -> Int\n{{\n    return {}\n}}\n",
        names.join(": Int, "),
        names.join("\n    return ")
    );
    // A search through every reserved word that was given as a name is slow here.
    let reserved = format!(
        "function g({}in: Int) -> Int\n{{\n    return var\n{}}}\n",
        "var: Int, ".repeat(many),
        "    return in\n".repeat(many)
    );
    attack_sources(
        &[("parameters.fam", &source), ("reserved.fam", &reserved)],
        &[("FAM0010", many + 1)],
        &[],
    );
}

#[test]
fn a_call_with_many_arguments_is_checked_in_time() {
    // A search for a comment from each argument to the end of the call is slow here.
    let names: Vec<_> = (0..40_000).map(|n| format!("p{n}")).collect();
    let source = format!(
        "function f({}: Int) -> Int\n{{\n    return f({})\n}}\n",
        names.join(": Int, "),
        names.join(", ")
    );
    attack_sources(&[("arguments.fam", &source)], &[], &[]);
}

#[test]
fn many_wrong_arguments_to_a_function_with_a_long_name_are_checked_in_time() {
    let many = 40_000;
    // The whole name in the problem of each argument is slow here, and takes more memory than the jail has.
    let name = "f".repeat(many);
    let parameters: Vec<_> = (0..many).map(|n| format!("p{n}: Int")).collect();
    let source = format!(
        "function {name}({}) -> Int\n{{\n    return {name}({})\n}}\n",
        parameters.join(", "),
        vec!["true"; many].join(", ")
    );
    attack_checked_sources(&[("arguments.fam", &source)], &[("FAM0012", many)]);
}

#[test]
fn many_calls_to_a_function_under_a_long_comment_are_checked_in_time() {
    let many = 40_000;
    // A search through the comment at each call is slow here, such as one for the name of the function that the call means.
    let source = format!(
        "{}function f() -> Int\n{{\n    return 1\n}}\n\nfunction g() -> Int\n{{\n{}}}\n",
        "// Gives one\n".repeat(many),
        "    return f()\n".repeat(many)
    );
    attack_sources(&[("calls.fam", &source)], &[], &[]);
}

#[test]
fn many_calls_to_private_functions_of_another_folder_are_checked_in_time() {
    let many = 30_000;
    // A search through every function at each call is slow here.
    let functions: Vec<_> = (0..many)
        .map(|n| format!("private function f{n}()\n{{}}\n"))
        .collect();
    let functions = functions.join("\n");
    let calls: Vec<_> = (0..many).map(|n| format!("    return f{n}()\n")).collect();
    let calls = format!("function g()\n{{\n{}}}\n", calls.concat());
    attack_checked_sources(
        &[("a/functions.fam", &functions), ("b/calls.fam", &calls)],
        &[("FAM0018", many)],
    );
}

#[test]
fn deep_source_never_overflows_the_stack_or_grows_without_bound() {
    let deep = 100_000;
    // Four more spaces stand before each block than before the one around it, so the whole formatted text would be 40 GB.
    let blocks = format!(
        "function f(b: Bool)\n{{\n{}{}}}\n",
        "if b {\n".repeat(deep),
        "}\n".repeat(deep)
    );
    let calls = format!(
        "function g(a: Int) -> Int\n{{\n    return {}a{}\n}}\n",
        "g(".repeat(deep),
        ")".repeat(deep)
    );
    attack(
        |project, _| {
            fill(
                project,
                &[
                    ("blocks.fam", blocks.as_bytes()),
                    ("calls.fam", calls.as_bytes()),
                ],
            );
        },
        |command, run, project| {
            assert_eq!((run.code, run.stderr.as_str()), (1, ""), "{command:?}");
            let code = if command == ["fmt"] {
                "FAM0007"
            } else {
                "FAM0006"
            };
            assert_reports(&run.stdout, &[(code, 1)], &["blocks.fam"]);
            assert!(
                bytes(&project.join("blocks.fam")) == blocks.as_bytes(),
                "{command:?} changed blocks.fam"
            );
        },
    );
}

#[test]
fn source_that_never_closes_what_it_opens_is_checked_in_time() {
    // A look back over the blank lines for the end of each call is slow here.
    let calls = format!(
        "function f()\n{{\n    return {}{}",
        "g(".repeat(20_000),
        "\n".repeat(160_000)
    );
    // A count of the open calls at each value is slow here.
    let comparisons = format!(
        "function h(b: Bool)\n{{\n    return {}",
        "d(b == ".repeat(20_000)
    );
    // A look back over the blank lines for the end of each block is slow here.
    let blocks = format!(
        "function k(b: Bool)\n{{\n{}{}",
        "if b {\n".repeat(20_000),
        "\n".repeat(160_000)
    );
    // A walk through all the calls inside each call is slow here.
    let inside = format!(
        "function m()\n{{\n    return g({}1{}",
        "g(".repeat(30_000),
        ")".repeat(30_000)
    );
    attack_sources(
        &[
            ("blocks.fam", &blocks),
            ("calls.fam", &calls),
            ("comparisons.fam", &comparisons),
            ("inside.fam", &inside),
        ],
        &[("FAM0005", 7)],
        &["blocks.fam", "calls.fam", "comparisons.fam", "inside.fam"],
    );
}

#[test]
fn many_comparisons_with_no_operator_are_checked_in_time() {
    let many = 30_000;
    // A search for the operator that goes on past the comparison is slow on these.
    let source = format!(
        "function f(a: Int, b: Int) -> Bool\n{{\n{}}}\n",
        "    return a = b\n".repeat(many)
    );
    attack_sources(
        &[("equals.fam", &source)],
        &[("FAM0005", many)],
        &["equals.fam"],
    );
}

#[test]
fn many_uses_of_a_name_above_many_lets_are_checked_in_time() {
    let many = 30_000;
    // A search through every use at each `let` is slow here. The `type` may declare the name, so no use is a problem.
    let source = format!(
        "type A = Int\n\nfunction f()\n{{\n{}{}}}\n",
        "    x = 1\n".repeat(many),
        "    let y = 1\n".repeat(many)
    );
    // A search at each `let` through the uses above its own block is slow here.
    let blocks = format!(
        "function g(b: Bool)\n{{\n{}{}}}\n",
        "    x = 1\n".repeat(many),
        "    if b {\n        let x = 1\n    }\n".repeat(many)
    );
    attack_sources(
        &[("blocks.fam", &blocks), ("lets.fam", &source)],
        &[("FAM0005", 1)],
        &["lets.fam"],
    );
}

#[test]
fn many_lets_of_a_reserved_word_are_checked_in_time() {
    let many = 60_000;
    // A list that gains the word at each `let` is slow to search at each value.
    let source = format!(
        "function f()\n{{\n{}}}\n",
        "    let match = 1\n".repeat(many)
    );
    attack_sources(
        &[("words.fam", &source)],
        &[("FAM0010", many)],
        &["words.fam"],
    );
}

#[test]
fn many_blocks_below_their_ifs_are_checked_in_time() {
    // No `else` is below any of these blocks, so a search for one that doesn't stop at the next code is slow here.
    let source = format!(
        "type A = Int\n\nfunction f(b: Bool)\n{{\n{}}}\n",
        "    if b\n\n    // c\n    {\n    }\n\n".repeat(30_000)
    );
    attack_sources(&[("below.fam", &source)], &[("FAM0005", 1)], &["below.fam"]);
}

#[test]
fn many_blocks_below_many_names_are_checked_in_time() {
    let many = 30_000;
    // A copy of the names at each block is slow here.
    let names: Vec<_> = (0..many).map(|n| format!("    let n{n} = 1\n")).collect();
    let source = format!(
        "function f(b: Bool)\n{{\n{}{}}}\n",
        names.concat(),
        "    if b {}\n".repeat(many)
    );
    attack_sources(&[("names.fam", &source)], &[], &[]);
}

#[test]
fn text_that_goes_on_over_many_lines_is_checked_in_time() {
    let unread = 30_000;
    let goes_on = format!(
        "function f()\n{{\n    elif a {{}}\n{}}}\n",
        "    else {}\n".repeat(100_000)
    );
    // No `else` is below any of these lines, so a search for one that doesn't stop at the next code is slow here.
    let no_else = format!("function g()\n{{\n{}}}\n", "    elif a {}\n".repeat(unread));
    // A look back to the value's start at each line is slow here.
    let chain = format!(
        "function h()\n{{\n    return \"a\"\n{}}}\n",
        "        .b\n".repeat(100_000)
    );
    // It has no problem. A search for the body's `}` at each `return` is slow here.
    let returns = format!(
        "function k() -> String\n{{\n{}}}\n",
        "    return \"a\"\n".repeat(100_000)
    );
    attack_sources(
        &[
            ("chain.fam", &chain),
            ("else.fam", &goes_on),
            ("no-else.fam", &no_else),
            ("returns.fam", &returns),
        ],
        &[("FAM0005", unread + 2)],
        &[],
    );
}

/// A test named `name`. Each of `lines` ends in its line break.
fn test_of(name: &str, lines: &str) -> String {
    format!("test     \"{name}\" {{\n{lines}}}\n")
}

#[test]
fn a_test_of_many_lines_is_checked_in_time() {
    let many = 30_000;
    // It has no problem. A look from each `expect` to the end of the file is slow here.
    let expects = test_of(
        "a",
        &("    expect true\n\n".repeat(many) + "    expect true\n"),
    );
    let givens = test_of("a", &"    given say\n".repeat(many));
    let mixed = test_of("a", &"    return\n    expect true\n".repeat(many));
    attack_sources(
        &[
            ("expects.fam", &expects),
            ("givens.fam", &givens),
            ("mixed.fam", &mixed),
        ],
        &[("FAM0005", 2 * many)],
        &[],
    );
}

#[test]
fn many_tests_and_many_late_lets_are_checked_in_time() {
    let expect = "    expect true\n";
    // A search through the names above each test is slow here.
    let tests: Vec<_> = (0..80_000)
        .map(|n| test_of(&n.to_string(), expect))
        .collect();
    attack_sources(&[("tests.fam", &tests.join("\n"))], &[], &[]);
    // A search for the first `expect` at each `let` is slow here.
    let many = 50_000;
    let lets = "    let    a = 1\n".repeat(many);
    let late = test_of("a", &[&lets, expect, &lets].concat());
    attack_checked_sources(&[("late.fam", &late)], &[("FAM0019", many)]);
    // A start from the name's first character at each one is slow here.
    let name = test_of(&r"\\".repeat(100_000), expect);
    attack_sources(&[("name.fam", &name)], &[], &[]);
}

#[test]
fn many_tests_and_a_test_of_many_lines_run_in_time() {
    let many = 40_000;
    let expect = "    expect \"a\" == \"a\"\n";
    // A walk through the whole file for each test is slow here.
    let tests: Vec<_> = (0..many).map(|n| test_of(&n.to_string(), expect)).collect();
    // A search through the test at each `expect` is slow here.
    let lines = test_of("lines", &expect.repeat(many));
    let dir = project(&[
        ("lines.fam", lines.as_bytes()),
        ("tests.fam", tests.join("\n").as_bytes()),
    ]);
    let run = run(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
}

#[test]
fn many_calls_to_many_functions_run_in_time() {
    let functions: Vec<_> = (0..25_000)
        .map(|n| format!("function f{n}(a: Bool) -> Bool\n{{\n    return a\n}}\n"))
        .collect();
    let each: Vec<_> = (0..25_000)
        .map(|n| format!("    expect f{n}(true)\n"))
        .collect();
    // A search through the functions reached so far is slow here at each call to the last one.
    let (calls, ends) = ("f24999(".repeat(100_000), ")".repeat(100_000));
    let test = format!("{}    expect {calls}true{ends}\n", each.concat());
    let dir = project(&[
        ("functions.fam", functions.join("\n").as_bytes()),
        ("test.fam", test_of("calls", &test).as_bytes()),
    ]);
    let run = run(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
}

#[test]
fn many_lets_that_read_the_first_and_the_one_above_run_in_time() {
    // A search through the locals so far at each name is slow here, from either end.
    let lets: Vec<_> = (1..70_000)
        .map(|n| format!("    let    a{n} = a0 == a{}\n", n - 1))
        .collect();
    let lines = format!("    let    a0 = true\n{}    expect a69999\n", lets.concat());
    let dir = project(&[("lets.fam", test_of("lets", &lines).as_bytes())]);
    let run = run(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
}

#[test]
fn a_deep_call_is_compiled_on_no_native_stack() {
    let deep = 100_000;
    let same = "function same(isSame: Bool) -> Bool\n{\n    return isSame\n}\n";
    let (calls, ends) = ("same(".repeat(deep), ")".repeat(deep));
    let test = test_of("deep", &format!("    expect {calls}true{ends}\n"));
    let dir = project(&[("a.fam", format!("{same}\n{test}").as_bytes())]);
    let run = run(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
}

#[test]
fn a_failed_comparison_of_a_long_side_under_a_long_name_is_printed_in_time() {
    // A look back over the text at each character is slow here, in the name and in the side.
    let (name, side) = ("n".repeat(1_500_000), "s".repeat(1_500_000));
    let test = test_of(&name, &format!("    expect \"{side}\" == \"b\"\n"));
    let dir = project(&[("a.fam", test.as_bytes())]);
    for args in [&["test"][..], &["test", "--json"]] {
        let run = run(dir.path(), args);
        assert_eq!((run.code, run.stderr.as_str()), (1, ""), "{args:?}");
        assert!(run.stdout.contains(&side), "{args:?}");
    }
}

#[test]
fn a_function_that_calls_itself_without_end_ends_its_test() {
    let lets: Vec<_> = (0..20_000)
        .map(|n| format!("    let a{n} = true\n"))
        .collect();
    let endless = format!(
        "function f() -> Bool\n{{\n{}    return f()\n}}\n",
        lets.concat()
    );
    let test = test_of("endless", "    expect f()\n");
    let dir = project(&[("a.fam", format!("{endless}\n{test}").as_bytes())]);
    let run = run(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let fault = "  Fault: More than 1,000,000 values are held at once.\n";
    assert!(run.stdout.contains(fault), "{}", run.stdout);
}

#[test]
fn broken_project_files_never_crash_fam() {
    let whole = "\u{feff}// a\r\nlanguage 0.1\r\n".as_bytes();
    let odd: [&[u8]; 5] = [
        b"\0",
        b"\xff",
        b"\r\r",
        b"language 0.1 0.1\n",
        b"language 0.1\nlanguage",
    ];
    for file in (0..=whole.len()).map(|n| &whole[..n]).chain(odd) {
        attack(
            |project, _| fill(project, &[("fam.project", file)]),
            |command, run, _| {
                assert!(
                    matches!(run.code, 0 | 1),
                    "{command:?} on {file:?} exit {}",
                    run.code
                );
                assert_eq!(run.stderr, "", "{command:?} on {file:?}");
            },
        );
    }
}

#[test]
fn every_command_is_attacked_or_left_out() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &[]);
    assert_eq!(run.code, 2);
    let (_, list) = run.stderr.rsplit_once(": ").unwrap();
    // Each name stands between two backticks.
    let listed: BTreeSet<&str> = list.split('`').skip(1).step_by(2).collect();
    let attacked: BTreeSet<&str> = COMMANDS.iter().map(|command| command[0]).collect();
    let left_out = BTreeSet::from(LEFT_OUT);
    assert!(attacked.is_disjoint(&left_out), "{attacked:?} {left_out:?}");
    assert_eq!(listed, &attacked | &left_out);
}

#[test]
#[ignore = "needs Docker on Linux, which CI's attacks job has"]
fn the_jail_denies_the_network_and_the_rest_of_the_disk() {
    assert!(
        std::env::var_os("FAM_JAIL").is_some(),
        "run the jail's test with `FAM_JAIL` set, so the attacks beside it run in the jail too"
    );
    let dir = tempfile::tempdir().unwrap();
    let (project, outside) = (dir.path().join("project"), dir.path().join("outside"));
    std::fs::create_dir(&project).unwrap();
    std::fs::create_dir(&outside).unwrap();
    let secret = outside.join("secret.txt");
    std::fs::write(&secret, "secret\n").unwrap();
    let in_jail = |bound, command: &[&str]| {
        let output = jail(&project, bound, command).output().unwrap();
        (
            output.status.code(),
            String::from_utf8(output.stderr).unwrap(),
        )
    };
    let second = Duration::from_secs(1);

    let (code, stderr) = in_jail(BOUND, &["cat", secret.to_str().unwrap()]);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("No such file or directory"), "{stderr}");
    let (code, stderr) = in_jail(BOUND, &["bash", "-c", "exec 3<>/dev/tcp/1.1.1.1/53"]);
    assert_eq!(code, Some(1), "{stderr}");
    assert!(stderr.contains("Network is unreachable"), "{stderr}");
    for path in ["/tmp/x", "/dev/shm/x"] {
        let (code, stderr) = in_jail(BOUND, &["touch", path]);
        assert_eq!(code, Some(1), "{path}: {stderr}");
    }
    assert_eq!(in_jail(BOUND, &["touch", "made"]), (Some(0), String::new()));
    assert_eq!(bytes(&project.join("made")), b"");
    assert_eq!(in_jail(second, &["sleep", "5"]).0, Some(124));
    let ignores_the_signal = "trap '' TERM; while :; do :; done";
    assert_eq!(
        in_jail(second, &["bash", "-c", ignores_the_signal]).0,
        Some(137)
    );
}
