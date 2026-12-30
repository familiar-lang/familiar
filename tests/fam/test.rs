use crate::common::{UNFORMATTED, fam};
use crate::files::{FORMATTED, project};

#[test]
fn tests_run_in_the_order_of_path_and_text_and_exit_0() {
    let quoted_and_last = r#"test     "a {name} and a \"quote\"" {
    expect true
}

// The place of a test is that of its name.
test     "last" {
    expect true
}
"#;
    let passes = "test     \"passes\" {\n    expect true\n}\n";
    let dir = project(&[
        ("b.fam", passes.as_bytes()),
        ("a/x.fam", quoted_and_last.as_bytes()),
    ]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    insta::assert_snapshot!("test_passed", run.stdout);
}

#[test]
fn a_format_problem_prints_above_the_tests_and_exits_1() {
    let dir = project(&[("a.fam", b"test \"passes\" {\n    expect true\n}\n")]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("test_format_problem", run.stdout);
}

#[test]
fn any_other_problem_stops_every_test_and_exits_1() {
    let source = b"test \"passes\" {\n    expect true\n}\n\ntest     \"names nothing\" {\n    expect missing\n}\n";
    let dir = project(&[("a.fam", source)]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("test_stopped", run.stdout);

    let no_test = project(&[("a.fam", b"say\n")]);
    let run = fam(no_test.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let end = "\n1 problem\nno test ran, since a problem above stops them\n";
    assert!(run.stdout.ends_with(end), "{}", run.stdout);
}

#[test]
fn a_project_with_no_tests_exits_1() {
    let dir = project(&[("hello.fam", FORMATTED.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("test_no_tests", run.stdout);

    let unformatted = project(&[("hello.fam", UNFORMATTED.as_bytes())]);
    let below_report = fam(unformatted.path(), &["test"]);
    assert_eq!((below_report.code, below_report.stderr.as_str()), (1, ""));
    let end = format!("\n1 problem\n\n{}", run.stdout);
    let stdout = below_report.stdout;
    assert!(stdout.ends_with(&end), "{stdout}");
}

#[test]
fn a_failed_comparison_over_two_lines_is_at_its_expect() {
    let source = b"test     \"fails\" {\n    expect \"a\" ==\n        \"b\"\n}\n";
    let dir = project(&[("a.fam", source)]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let failed = "\nfail  a.fam:1  fails\n      a.fam:2  The two sides differ.\n";
    assert!(run.stdout.contains(failed), "{}", run.stdout);
}

#[test]
fn composed_and_decomposed_forms_differ() {
    let source = "test     \"differ\" {\n    expect \"\u{e9}\" != \"e\u{301}\"\n}\n";
    let dir = project(&[("a.fam", source.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""), "{}", run.stdout);
}

#[test]
fn control_characters_in_a_name_and_a_side_are_escaped() {
    let source = "test     \"a\u{1b}b\" {\n    expect \"a\u{7f}b\" == \"b\"\n}\n";
    let dir = project(&[("a.fam", source.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let failed = r#"fail  a.fam:1  a\u{1b}b
      a.fam:2  The two sides differ.
      actual    "a\u{7f}b"
      expected  "b"
"#;
    assert!(run.stdout.starts_with(failed), "{:?}", run.stdout);
}

#[test]
fn a_form_that_cant_run_yet_stops_every_test_and_exits_2() {
    let source = r#"test     "passes" {
    expect true
}

test "holds a brace" {
    expect true
    expect "{name}" == "a"
}
"#;
    let dir = project(&[("a.fam", source.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("test_cant_run", run.stderr);
}
