use super::compile;
use crate::checker::check;
use crate::syntax::parse;

/// The first form that can't run when `roots` are compiled, its place and the root's. `source` has no problem but its format.
fn unsupported(source: &str, roots: &[usize]) -> (&'static str, String, String) {
    let parses = [parse("a.fam", source)];
    let checked = check(&parses, true);
    assert!(
        parses[0].is_whole() && checked.problems.is_empty(),
        "{source}"
    );
    let found = compile(&checked.declarations, roots).err().expect(source);
    (found.form, found.at.to_string(), found.root.to_string())
}

#[test]
fn a_form_that_cant_run_yet_is_named_with_its_place() {
    let brace = "a string with a `{` in it";
    let escape = r#"a string with an escape other than `\"` or `\\`"#;
    for (line, form) in [
        ("expect 1 == 1", "a number"),
        ("expect \"a\" <\n        \"b\"", "this comparison"),
        (r#"expect "a" <= "b""#, "this comparison"),
        (r#"expect "a" > "b""#, "this comparison"),
        (r#"expect "a" >= "b""#, "this comparison"),
        (r#"expect "\n" == "a""#, escape),
        (r#"expect "{a}\n" == "a""#, brace),
        (r#"expect "\{a}\n" == "a""#, escape),
        (r#"expect "a" < "a{b}""#, brace),
        (r#"expect f("a" < "b")"#, "this comparison"),
    ] {
        let source = format!(
            r#"function f(isSame: Bool) -> Bool
{{
    return isSame
}}

// The place of a test is that of its name.
test     "first" {{
    {line}
    expect 1 == 1
}}

test     "second" {{
    expect 1 == 1
}}
"#
        );
        assert_eq!(
            unsupported(&source, &[1, 2]),
            (form, "a.fam:8".to_owned(), "a.fam:7".to_owned()),
            "{line}"
        );
    }
}

#[test]
fn a_test_that_is_no_root_isnt_compiled() {
    let source =
        "test     \"no root\" {\n    expect 1 == 1\n}\n\ntest     \"root\" {\n    expect true\n}\n";
    let parses = [parse("a.fam", source)];
    let checked = check(&parses, true);
    let program = compile(&checked.declarations, &[1]).ok().unwrap();
    let names: Vec<_> = program.tests.iter().map(|test| &test.name).collect();
    assert_eq!(names, ["root"]);
}

#[test]
fn a_function_that_two_tests_reach_is_compiled_once() {
    let source = r#"function f() -> Bool
{
    return true
}

test     "a" {
    expect f()
}

test     "b" {
    expect f()
}
"#;
    let parses = [parse("a.fam", source)];
    let checked = check(&parses, true);
    let program = compile(&checked.declarations, &[1, 2]).ok().unwrap();
    assert_eq!(program.functions.len(), 1);
}

#[test]
fn the_first_form_is_found_body_by_body() {
    for (body, form, at) in [
        ("return h()", "a number", "a.fam:8"),
        (
            "if 1 == 1 {\n        return true\n    }\n    return false",
            "an `if`",
            "a.fam:19",
        ),
    ] {
        let source = format!(
            r#"test     "calls f and then g" {{
    expect f() == g()
}}

function g() -> Bool
{{
    let isOne =
        1 == 1
    return isOne
}}

function h() -> Bool
{{
    return 1 == 1
}}

function f() -> Bool
{{
    {body}
}}
"#
        );
        assert_eq!(
            unsupported(&source, &[0]),
            (form, at.to_owned(), "a.fam:1".to_owned()),
            "{body}"
        );
    }
}

#[test]
fn a_function_that_returns_nothing_isnt_compiled() {
    for (body, at) in [
        ("{\n    return\n}", "a.fam:4"),
        ("{\n    let a = true\n}", "a.fam:3"),
        ("{}", "a.fam:3"),
    ] {
        let source =
            format!("// The place of a function is that of its name.\nfunction f()\n{body}\n");
        assert_eq!(
            unsupported(&source, &[0]),
            ("this", at.to_owned(), "a.fam:2".to_owned()),
            "{body}"
        );
    }
}
