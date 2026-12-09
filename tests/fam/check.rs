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

#[test]
fn a_line_that_isnt_a_declaration_prints_its_problem_and_exits_1() {
    let text = "say hello\n\n// Says hello.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";
    let dir = project(&[("hello.fam", text.as_bytes())]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_not_a_declaration", run.stdout);
}

#[test]
fn a_broken_signature_prints_its_problem_and_exits_1() {
    let text = "// Says hello.\nfunction hello( -> String\n{\n    return \"Hello, world!\"\n}\n";
    let dir = project(&[("hello.fam", text.as_bytes())]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_syntax_problem", run.stdout);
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
    let dir = project(&[("b.fam", b"\xff"), ("a/x.fam", b"\xff")]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(locations(&run.stdout), ["a/x.fam:1", "b.fam:1"]);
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
    assert!(run.stderr.starts_with("fam: the name `"), "{}", run.stderr);
}

#[test]
fn check_json_on_a_clean_project_is_exactly_one_line() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    assert_eq!(
        run.stdout,
        "{\"formatVersion\":1,\"positionEncoding\":\"utf-8\",\"problems\":[]}\n"
    );
}

#[test]
fn check_json_on_a_problem() {
    let dir = project(&[("fam.project", b"language\n")]);
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_language_line_json", run.stdout);
}

#[test]
fn check_json_on_a_whole_file_problem_has_no_line_or_column() {
    let dir = project(&[]);
    link_file(&dir.path().join("gone"), &dir.path().join("hello.fam"));
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("check_linked_source_json", run.stdout);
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

/// A source in the one layout. Its comment holds `é`, two bytes in UTF-8, so one cut falls inside a character.
const HELLO: &str = "// Says hello from the café.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";

#[test]
fn check_survives_truncated_and_odd_files() {
    let mut files: Vec<(String, Vec<u8>)> = (0..=HELLO.len())
        .map(|n| (format!("cut-{n:03}.fam"), HELLO.as_bytes()[..n].to_vec()))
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
