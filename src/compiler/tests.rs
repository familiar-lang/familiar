use super::compile;
use crate::checker::check;
use crate::syntax::parse;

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
        ("expect f(true)", "this"),
        ("let    a = true", "this"),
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
        let parses = [parse("a.fam", &source)];
        let checked = check(&parses, true);
        assert!(
            parses[0].is_whole() && checked.problems.is_empty(),
            "{line}"
        );
        let found = compile(&checked.declarations, &[1, 2]).err().expect(line);
        assert_eq!(
            (found.form, found.at.to_string(), found.root.to_string()),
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
