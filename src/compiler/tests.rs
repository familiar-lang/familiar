use super::compile;
use crate::checker::check;
use crate::syntax::parse;

#[test]
fn a_form_that_cant_run_yet_is_named_with_its_place() {
    let brace = "a string with a `{` in it";
    let escape = r#"a string with an escape other than `\"` or `\\`"#;
    for (line, form) in [
        ("expect 1 == 1", "a number"),
        (r#"expect "a" < "b""#, "this comparison"),
        (r#"expect "a" <= "b""#, "this comparison"),
        (r#"expect "a" > "b""#, "this comparison"),
        (r#"expect "a" >= "b""#, "this comparison"),
        (r#"expect "{a}" == "a""#, brace),
        (r#"expect "\n" == "a""#, escape),
        ("expect f(true)", "this"),
        ("let    a = true", "this"),
        (r#"expect "{a}\n" == "a""#, brace),
        (r#"expect "\n{a}\n" == "a""#, escape),
        (r#"expect "a" < "{b}""#, brace),
        (r#"expect f("a" < "b")"#, "this comparison"),
    ] {
        let source = format!(
            r#"function f(isSame: Bool) -> Bool
{{
    return isSame
}}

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
            (form, "a.fam:7".to_owned(), "a.fam:6".to_owned()),
            "{line}"
        );
    }
}
