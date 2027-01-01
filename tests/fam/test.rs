use crate::common::{UNFORMATTED, fam};
use crate::files::{FORMATTED, fill, project};

/// What a text that no test's name contains prints.
fn no_match(text: &str) -> String {
    let shown = text.replace('\u{1b}', r"\u{1b}");
    format!("no test matched `{shown}`. `fam test` chooses tests by name, never by file.\n")
}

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
fn a_text_runs_only_the_tests_whose_name_contains_it() {
    let source = r#"test     "It \"greets\"" {
    expect true
}

test     "can't run yet" {
    expect "{name}" == "a"
}

test     "It \"greets\" twice" {
    expect false
}
"#;
    let dir = project(&[("a.fam", source.as_bytes())]);
    let run = fam(dir.path(), &["test", "It \"greets"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("test_text", run.stdout);

    for text in ["it \"greets", "a.fam", "greets ", "\u{1b}"] {
        let run = fam(dir.path(), &["test", text]);
        assert_eq!(
            (run.code, run.stdout, run.stderr.as_str()),
            (1, no_match(text), "")
        );
    }
}

#[test]
fn an_empty_text_is_a_full_run() {
    let dir = project(&[("a.fam", b"test     \"passes\" {\n    expect true\n}\n")]);
    let full = fam(dir.path(), &["test"]);
    let run = fam(dir.path(), &["test", ""]);
    assert_eq!(
        (run.code, run.stdout, run.stderr.as_str()),
        (0, full.stdout, "")
    );
    let run = fam(dir.path(), &["test", "ss"]);
    let one = "pass  a.fam:1  passes\n\n1 of 1 test: 1 passed, 0 failed\n";
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, one, "")
    );

    let no_tests = project(&[("hello.fam", FORMATTED.as_bytes())]);
    let run = fam(no_tests.path(), &["test", ""]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert!(run.stdout.starts_with("no tests\n"), "{}", run.stdout);
    let run = fam(no_tests.path(), &["test", "hello"]);
    assert_eq!(
        (run.code, run.stdout, run.stderr.as_str()),
        (1, no_match("hello"), "")
    );
}

#[test]
fn a_text_leaves_every_problem_in() {
    let passes = b"test     \"passes\" {\n    expect true\n}\n";
    let wrong = b"test     \"left out\" {\n    expect missing\n}\n";
    let dir = project(&[("a.fam", passes), ("b.fam", wrong)]);
    let run = fam(dir.path(), &["test", "passes"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let end = "\n1 problem\nno test ran, since a problem above stops them\n";
    assert!(run.stdout.ends_with(end), "{}", run.stdout);

    let unformatted = b"test \"left out\" {\n    expect true\n}\n";
    fill(dir.path(), &[("b.fam", unformatted)]);
    let report = fam(dir.path(), &["check"]).stdout;
    let results = "pass  a.fam:1  passes\n\n1 of 2 tests: 1 passed, 0 failed\n";
    for (text, below) in [("passes", results.to_owned()), ("x", no_match("x"))] {
        let run = fam(dir.path(), &["test", text]);
        assert_eq!(
            (run.code, run.stdout, run.stderr.as_str()),
            (1, format!("{report}\n{below}"), "")
        );
    }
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

#[test]
fn only_what_a_test_reaches_has_to_run() {
    let pick = b"function pick(isSame: Bool) -> String\n{\n    if isSame {\n        return \"a\"\n    }\n    return \"b\"\n}\n";
    let through = b"function through() -> String\n{\n    return pick(true)\n}\n";
    let passes = b"test     \"passes\" {\n    expect true\n}\n";
    let dir = project(&[("a.fam", pick), ("b.fam", through), ("c.fam", passes)]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));

    let reaches = r#"test     "reaches it" {
    expect through() == "a"
}

test     "reaches it below" {
    expect through() == "a"
    expect 1 == 1
}
"#;
    fill(dir.path(), &[("c.fam", reaches.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    let named = "fam: can't run an `if` yet, at a.fam:3, which the test at c.fam:1 reaches, ";
    assert!(run.stderr.starts_with(named), "{}", run.stderr);
}

#[test]
fn ten_thousand_calls_may_be_open_and_no_more() {
    let mut functions = vec!["function f0() -> Bool\n{\n    return true\n}\n".to_owned()];
    functions.extend((1..=10_000).map(|n| {
        let above = n - 1;
        format!("\nfunction f{n}() -> Bool\n{{\n    return f{above}()\n}}\n")
    }));
    let tests = r#"test     "ten thousand" {
    expect f9999()
}

test     "one more" {
    expect f10000()
}
"#;
    let dir = project(&[
        ("f.fam", functions.concat().as_bytes()),
        ("tests.fam", tests.as_bytes()),
    ]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let results = "pass  tests.fam:1  ten thousand
fail  tests.fam:5  one more
      f.fam:8  Fault: More than 10,000 calls are open at once.

2 tests: 1 passed, 1 failed
";
    assert!(run.stdout.starts_with(results), "{}", run.stdout);
}

#[test]
fn a_place_is_in_the_file_of_its_line() {
    let calls =
        |name, called| format!("function {name}() -> Bool\n{{\n    return {called}()\n}}\n");
    let same = "function same(text: String) -> String\n{\n    return text\n}\n";
    let tests = r#"test     "differ" {
    expect same("a") == "b"
}

test     "never ends" {
    expect ping()
}
"#;
    let dir = project(&[
        ("a.fam", calls("ping", "pong").as_bytes()),
        ("b.fam", calls("pong", "ping").as_bytes()),
        ("c.fam", same.as_bytes()),
        ("d.fam", tests.as_bytes()),
    ]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let results = r#"fail  d.fam:1  differ
      d.fam:2  The two sides differ.
      actual    "a"
      expected  "b"
fail  d.fam:5  never ends
      b.fam:3  Fault: "#;
    assert!(run.stdout.starts_with(results), "{}", run.stdout);
}

#[test]
fn a_fault_over_two_lines_is_at_its_call() {
    let source = b"function f() -> Bool\n{\n    let last =\n        f()\n    return last\n}\n\ntest     \"fails\" {\n    expect f()\n}\n";
    let dir = project(&[("a.fam", source)]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let failed = "\nfail  a.fam:8  fails\n      a.fam:4  Fault: ";
    assert!(run.stdout.contains(failed), "{}", run.stdout);
}

#[test]
fn a_million_values_may_be_held_and_no_more() {
    let lets = |start, count| {
        let lets: Vec<_> = (0..count)
            .map(|n| format!("    {start}a{n} = true\n"))
            .collect();
        lets.concat()
    };
    // Each call holds 100 values and the first test 99, so with its argument the 10,000th call starts with a million. The next one is past both limits.
    let source = format!(
        r#"function f(a: Bool) -> Bool
{{
{}    return f(a)
}}

test     "a million" {{
{}    expect f(true)
}}

test     "one more" {{
{}    expect f(true)
}}
"#,
        lets("let ", 99),
        lets("let    ", 99),
        lets("let    ", 100)
    );
    let dir = project(&[("a.fam", source.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let results = "fail  a.fam:105  a million
      a.fam:102  Fault: More than 10,000 calls are open at once.
fail  a.fam:208  one more
      a.fam:102  Fault: More than 1,000,000 values are held at once.
";
    assert!(run.stdout.starts_with(results), "{}", run.stdout);
}

#[test]
fn a_test_calls_the_functions_of_its_own_folder() {
    let labelled = |label| {
        format!(
            r#"private function label() -> String
{{
    return "{label}"
}}

test     "label" {{
    expect label() == "{label}"
}}
"#
        )
    };
    let dir = project(&[
        ("a/x.fam", labelled("a").as_bytes()),
        ("b/x.fam", labelled("b").as_bytes()),
    ]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""), "{}", run.stdout);
}

#[test]
fn a_function_is_tested_end_to_end() {
    let greeting = include_str!("cases/greeting.fam");
    let dir = project(&[("greeting.fam", greeting.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    insta::assert_snapshot!("test_end_to_end_passed", run.stdout);

    let run = fam(dir.path(), &["test", "greets"]);
    let greets = "pass  greeting.fam:14  greets the world\n\n1 of 2 tests: 1 passed, 0 failed\n";
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, greets, "")
    );

    let changed = greeting
        .replace("== \"Hello, world\"", "== \"Hello, World\"")
        .replace("    return text", "  return text");
    fill(dir.path(), &[("greeting.fam", changed.as_bytes())]);
    let run = fam(dir.path(), &["test"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("test_end_to_end", run.stdout);
}
