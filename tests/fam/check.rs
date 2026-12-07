use crate::common::{fam, link_file, project};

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
    link_file(&dir.path().join("gone"), &dir.path().join("hello.fam"));
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_linked_source", run.stdout);
}

/// The location of each problem `fam check` printed, in order.
fn locations(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|line| line.starts_with("FAM"))
        .filter_map(|line| line.rsplit("  ").next())
        .collect()
}

#[test]
fn check_reports_problems_from_every_file_in_path_order() {
    let dir = project(&[("b/y.fam", b"\xff"), ("a/c/x.fam", b"\xff")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(locations(&run.stdout), ["a/c/x.fam:1", "b/y.fam:1"]);
    assert!(run.stdout.ends_with("\n2 problems\n"), "{}", run.stdout);
}

#[test]
fn check_escapes_del_and_c1_in_a_printed_path() {
    let dir = project(&[("\u{7f}\u{9b}.fam", b"\xff")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(locations(&run.stdout), [r"\u{7f}\u{9b}.fam:1"]);
}

#[cfg(unix)]
#[test]
fn check_escapes_esc_lf_and_cr_in_a_printed_path() {
    let dir = project(&[("a\u{1b}\n\r.fam", b"\xff")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(locations(&run.stdout), [r"a\u{1b}\u{a}\u{d}.fam:1"]);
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
    assert_eq!(
        run.stderr,
        "fam: the name `\u{fffd}.fam` isn't valid Unicode. Rename it, then run `fam` again.\n"
    );
}
