use std::path::Path;

use crate::common::{Run, UNFORMATTED, codes, fam, problems};
use crate::files::{FILE_LIMIT, bytes, calling_private, link_file, link_folder, project};

#[test]
fn a_bad_project_file_prints_its_problem_and_exits_1() {
    let dir = project(&[("fam.project", b"language\n")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_language_line", run.stdout);
}

#[test]
fn a_project_file_that_isnt_utf8_prints_its_problem_and_exits_1() {
    let dir = project(&[("fam.project", b"\n\xff\n")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_not_utf8", run.stdout);
}

#[test]
fn a_linked_source_prints_its_problem_and_exits_1() {
    let dir = project(&[]);
    if !link_file(&dir.path().join("gone"), &dir.path().join("hello.fam")) {
        return;
    }
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_linked_source", run.stdout);
}

#[test]
fn a_file_too_large_prints_its_problem_and_exits_1() {
    let dir = project(&[("big.fam", &vec![b'\n'; FILE_LIMIT + 1])]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_file_too_large", run.stdout);
}

#[test]
fn check_json_on_a_format_problem() {
    let dir = project(&[("hello.fam", UNFORMATTED.as_bytes())]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_format_problem_json", run.stdout);
}

#[test]
fn a_bad_project_file_doesnt_hide_an_unknown_name_and_a_source_that_isnt_read_does() {
    let order = "function f() -> Order\n{}\n";
    let call = "function f() -> Int\n{\n    return g()\n}\n";
    for (path, bytes, expected) in [
        (
            "fam.project",
            &b"language 9\n"[..],
            &["FAM0011", "FAM0002"][..],
        ),
        ("b.fam", b"\xff", &["FAM0001"]),
    ] {
        for source in [order, call] {
            let dir = project(&[("a.fam", source.as_bytes()), (path, bytes)]);
            let run = fam(dir.path(), &["check"]);
            assert_eq!((run.code, run.stderr.as_str()), (1, ""));
            assert_eq!(codes(&run.stdout), expected, "{}", run.stdout);
        }
    }
}

#[test]
fn check_reports_problems_from_every_file_in_path_order() {
    let dir = project(&[("b.fam", b"\xff"), ("a/x.fam", b"\xff")]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(
        problems(&run.report()),
        [
            ("FAM0001", "a/x.fam", Some(1)),
            ("FAM0001", "b.fam", Some(1)),
        ]
    );
}

#[test]
fn a_clash_over_two_sources_is_at_the_later_path() {
    let f = b"function f()\n{}\n";
    let dir = project(&[("b.fam", f), ("a/x.fam", f)]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let report = run.report();
    assert_eq!(problems(&report), [("FAM0008", "b.fam", Some(1))]);
    assert_eq!(report["problems"][0]["see"]["path"], "a/x.fam");
}

#[test]
fn a_call_to_another_folders_private_function_prints_its_problem_and_exits_1() {
    let dir = calling_private("greetings/other.fam");
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_private_name", run.stdout);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let problem = &run.report()["problems"][0];
    assert_eq!(problem["location"]["column"], 12);
    assert_eq!(problem["see"]["column"], 18);
}

#[test]
fn check_escapes_del_and_c1_in_a_printed_path() {
    let dir = project(&[("\u{7f}\u{9b}.fam", b"\xff")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(codes(&run.stdout), ["FAM0001"]);
    let first_line = run.stdout.lines().next().unwrap();
    assert!(
        first_line.ends_with(r"  \u{7f}\u{9b}.fam:1"),
        "{first_line}"
    );
}

#[cfg(unix)]
#[test]
fn check_escapes_esc_lf_and_cr_in_a_printed_path() {
    let dir = project(&[("a\u{1b}\n\r.fam", b"\xff")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(codes(&run.stdout), ["FAM0001"]);
    let first_line = run.stdout.lines().next().unwrap();
    assert!(
        first_line.ends_with(r"  a\u{1b}\u{a}\u{d}.fam:1"),
        "{first_line}"
    );
}

#[cfg(unix)]
#[test]
fn check_stops_at_the_first_tool_error_and_prints_no_report() {
    use std::os::unix::ffi::OsStrExt;
    let dir = project(&[("bad.fam", b"\xff")]);
    let name = std::ffi::OsStr::from_bytes(b"\xff.fam");
    std::fs::write(dir.path().join(name), b"").unwrap();
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(run.stderr.starts_with("fam: the name `"), "{}", run.stderr);
}

#[test]
fn check_json_on_a_clean_project_is_exactly_one_line() {
    let dir = project(&[]);
    for args in [vec!["check", "--json"], vec!["check", "--json", "--json"]] {
        let run = fam(dir.path(), &args);
        assert_eq!((run.code, run.stderr.as_str()), (0, ""), "{args:?}");
        assert_eq!(
            run.stdout, "{\"formatVersion\":1,\"positionEncoding\":\"utf-8\",\"problems\":[]}\n",
            "{args:?}"
        );
    }
}

#[test]
fn json_columns_count_utf8_code_units() {
    let dir = project(&[("a.fam", b"\xc3\xa9\xff")]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert!(
        run.stdout
            .contains(r#""location":{"path":"a.fam","line":1,"column":3}"#),
        "{}",
        run.stdout
    );
}

#[test]
fn check_json_escapes_del_and_c1_in_a_path() {
    let dir = project(&[("\u{7f}\u{9b}.fam", b"\xff")]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert!(
        run.stdout.contains(r#""path":"\u007f\u009b.fam""#),
        "{}",
        run.stdout
    );
    assert!(!run.stdout.contains(['\u{7f}', '\u{9b}']), "{}", run.stdout);
}

#[cfg(unix)]
#[test]
fn check_json_escapes_esc_in_a_path() {
    let dir = project(&[("a\u{1b}.fam", b"\xff")]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert!(
        run.stdout.contains(r#""path":"a\u001b.fam""#),
        "{}",
        run.stdout
    );
    assert!(!run.stdout.contains('\u{1b}'), "{}", run.stdout);
}

/// Its `é` is two bytes in UTF-8, so cutting it at every byte puts one cut inside a character.
const FORMATTED_CAFE: &str = "// Says hello from the café.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";

#[test]
fn check_survives_truncated_and_odd_files() {
    let mut files: Vec<(String, Vec<u8>)> = (0..=FORMATTED_CAFE.len())
        .map(|n| {
            (
                format!("cut-{n:03}.fam"),
                FORMATTED_CAFE.as_bytes()[..n].to_vec(),
            )
        })
        .collect();
    files.push((
        "ascii.fam".to_owned(),
        (0..=127u8).cycle().take(512).collect(),
    ));
    let files: Vec<(&str, &[u8])> = files
        .iter()
        .map(|(name, bytes)| (name.as_str(), bytes.as_slice()))
        .collect();
    let dir = project(&files);
    for args in [vec!["check"], vec!["check", "--json"]] {
        let run = fam(dir.path(), &args);
        assert!(
            matches!(run.code, 0 | 1),
            "{args:?} exit {}: {}",
            run.code,
            run.stderr
        );
        assert_eq!(run.stderr, "", "{args:?}");
    }
}

#[test]
fn a_crlf_checkout_is_one_problem_per_file_and_fmt_fixes_it() {
    let crlf = FORMATTED_CAFE.replace('\n', "\r\n");
    let goodbye = crlf.replace("hello()", "goodbye()");
    let dir = project(&[("a.fam", crlf.as_bytes()), ("b.fam", goodbye.as_bytes())]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(
        problems(&run.report()),
        [("FAM0006", "a.fam", Some(1)), ("FAM0006", "b.fam", Some(1))]
    );

    assert_eq!(fam(dir.path(), &["fmt"]).code, 0);
    let run = fam(dir.path(), &["check"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "no problems\n", "")
    );
}

#[test]
fn a_source_with_a_syntax_problem_gets_no_format_problem() {
    let broken = FORMATTED_CAFE
        .replace("hello()", "hello(")
        .replace('\n', "\r\n");
    let dir = project(&[("a.fam", broken.as_bytes()), ("b.fam", b"say hello\r\n")]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(
        problems(&run.report()),
        [("FAM0005", "a.fam", Some(2)), ("FAM0004", "b.fam", Some(1))]
    );
}

/// Makes `notes` in the project folder `root`, runs `fam` in both, and checks that both give the same. For a run that writes nothing.
#[track_caller]
fn fam_in_root_and_notes(root: &Path, args: &[&str]) -> Run {
    let notes = root.join("notes");
    std::fs::create_dir_all(&notes).unwrap();
    let in_root = fam(root, args);
    let in_notes = fam(&notes, args);
    assert_eq!(
        (in_root.code, &in_root.stdout, &in_root.stderr),
        (in_notes.code, &in_notes.stdout, &in_notes.stderr),
        "{args:?} in the project folder, then in `notes`"
    );
    in_root
}

#[test]
fn check_reads_a_project_end_to_end() {
    // The README's quick start has this source, the `language` line and what `fam check` and `fam test` print for them. Change them together.
    let hello = r#"// Says hello.
function hello() -> String
{
    return "Hello, world"
}

test     "says hello" {
    expect hello() == "Hello, world"
}
"#;
    let dir = project(&[
        ("hello.fam", hello.as_bytes()),
        ("build/broken.fam", b"say hello\n"),
        (".hidden/broken.fam", b"say hello\n"),
        ("nested/broken.fam", b"say hello\n"),
        ("nested/fam.project", b"language 0.1\n"),
    ]);
    let root = dir.path();

    let run = fam_in_root_and_notes(root, &["check"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "no problems\n", "")
    );

    let run = fam_in_root_and_notes(root, &["test"]);
    let passed = "pass  hello.fam:7  says hello

1 test: 1 passed, 0 failed
caller refusals: 0 of 0 covered, 0 on routes and 0 in caller functions
checks of the caller: 0 of 0 make a difference
";
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, passed, "")
    );

    let broken = r#"say hello

function greet( -> String
{
    return "Hi"
}

function farewell() -> String
{
    return "Bye"
}

say hello
"#;
    std::fs::write(root.join("broken.fam"), broken).unwrap();
    let run = fam_in_root_and_notes(root, &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_end_to_end", run.stdout);
    let run = fam_in_root_and_notes(root, &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_end_to_end_json", run.stdout);

    std::fs::write(root.join("bad.fam"), b"\xff").unwrap();
    // The folder outside holds no `fam.project`: a folder with one is skipped, so a followed link to it would add no problem.
    let outside = tempfile::tempdir().unwrap();
    std::fs::write(outside.path().join("broken.fam"), "say hello\n").unwrap();
    link_folder(outside.path(), &root.join("shared.fam"));
    let run = fam_in_root_and_notes(root, &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(
        problems(&run.report()),
        [
            ("FAM0001", "bad.fam", Some(1)),
            ("FAM0004", "broken.fam", Some(1)),
            ("FAM0005", "broken.fam", Some(3)),
            ("FAM0004", "broken.fam", Some(13)),
            ("FAM0003", "shared.fam", None),
        ]
    );

    let run = fam(root, &["chekc"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(run.stderr.contains("`check`"), "{}", run.stderr);
}

#[test]
fn check_reports_names_and_types_end_to_end() {
    let branches = include_bytes!("cases/branches.fam");
    let dir = project(&[("branches.fam", branches)]);
    let root = dir.path();

    let run = fam_in_root_and_notes(root, &["check"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "no problems\n", "")
    );

    let first_problems = include_bytes!("cases/first-problems.fam");
    std::fs::write(root.join("first-problems.fam"), first_problems).unwrap();
    let run = fam_in_root_and_notes(root, &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_names_and_types", run.stdout);
    let run = fam_in_root_and_notes(root, &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_names_and_types_json", run.stdout);

    let run = fam_in_root_and_notes(root, &["fmt"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(codes(&run.stdout), ["FAM0010", "FAM0017", "FAM0005"]);
    assert_eq!(bytes(&root.join("branches.fam")), branches);
    assert_eq!(bytes(&root.join("first-problems.fam")), first_problems);
}

#[test]
fn the_projects_that_the_performance_job_times_have_no_problem() {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("perf");
    #[expect(
        clippy::disallowed_methods,
        reason = "the test lists a folder of this repo, not one of a project"
    )]
    let projects = std::fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap());
    for project in projects {
        let run = fam(&folder.join(&project), &["check"]);
        assert_eq!(
            (run.code, run.stderr.as_str()),
            (0, ""),
            "in `perf/{project}`\n{}",
            run.stdout
        );
    }

    // The test in `perf/calls` takes seconds in a debug build, so only the workflow runs it.
    let run = fam(&folder.join("hello"), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""), "{}", run.stdout);
}
