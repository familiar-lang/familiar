use super::{Signature, check};
use crate::problems::{Code, Problem};
use crate::syntax::{NodeKind, parse};

const F: &str = "function f()\n{}\n";

/// The problems of sources given as a path and a text.
fn checked(sources: &[(&str, &str)], all_read: bool) -> Vec<Problem> {
    let parses: Vec<_> = sources
        .iter()
        .map(|(path, text)| parse(path, text))
        .collect();
    check(&parses, all_read)
}

/// The place of each name clash and the place it sees, for sources given as a path and a text.
fn clashes(sources: &[(&str, &str)]) -> Vec<String> {
    checked(sources, true)
        .iter()
        .filter(|problem| problem.code() == Code::NameClash)
        .map(|problem| format!("{} sees {}", problem.location(), problem.see().unwrap()))
        .collect()
}

#[test]
fn private_functions_clash_only_where_one_folder_can_call_both() {
    const F_OF_ORDER: &str = "function f(a: Order)\n{}\n";
    const PRIVATE: &str = "private function f()\n{}\n";
    const PRIVATE_OF_ORDER: &str = "private function f(a: Order)\n{}\n";
    const COMMENTED: &str = "// Says f.\nprivate function f()\n{}\n";
    const NAMED_PRIVATE: &str = "function private()\n{}\n";
    let rows: [(&[_], &[&str]); 16] = [
        (&[("a/x.fam", PRIVATE), ("b/y.fam", PRIVATE)], &[]),
        (&[("a/x.fam", PRIVATE), ("y.fam", PRIVATE)], &[]),
        (
            &[("a/b/x.fam", PRIVATE), ("a/c/y.fam", PRIVATE)],
            &["a/c/y.fam:1 sees a/b/x.fam:1"],
        ),
        (
            &[("x.fam", PRIVATE), ("y.fam", PRIVATE)],
            &["y.fam:1 sees x.fam:1"],
        ),
        (
            &[("a/x.fam", PRIVATE), ("b/y.fam", F)],
            &["b/y.fam:1 sees a/x.fam:1"],
        ),
        (
            &[("a/x.fam", F), ("b/y.fam", PRIVATE)],
            &["b/y.fam:1 sees a/x.fam:1"],
        ),
        (&[("a/x.fam", PRIVATE), ("b/y.fam", PRIVATE_OF_ORDER)], &[]),
        (
            &[("a/x.fam", PRIVATE), ("a/y.fam", PRIVATE_OF_ORDER)],
            &["a/y.fam:1 sees a/x.fam:1"],
        ),
        (
            &[("a/x.fam", PRIVATE), ("b/y.fam", F_OF_ORDER)],
            &["b/y.fam:1 sees a/x.fam:1"],
        ),
        (&[("a/x.fam", COMMENTED), ("b/y.fam", COMMENTED)], &[]),
        (
            &[("a/x.fam", NAMED_PRIVATE), ("b/y.fam", NAMED_PRIVATE)],
            &["b/y.fam:1 sees a/x.fam:1"],
        ),
        (
            &[("a/x.fam", PRIVATE), ("b/y.fam", PRIVATE), ("c.fam", F)],
            &["c.fam:1 sees a/x.fam:1"],
        ),
        (
            &[("a/x.fam", PRIVATE), ("b.fam", PRIVATE), ("c.fam", F)],
            &["c.fam:1 sees a/x.fam:1"],
        ),
        (
            &[("a/x.fam", PRIVATE), ("a/y.fam", F), ("a/z.fam", PRIVATE)],
            &["a/y.fam:1 sees a/x.fam:1", "a/z.fam:1 sees a/x.fam:1"],
        ),
        (
            &[("a.fam", F), ("b/x.fam", PRIVATE), ("b/y.fam", PRIVATE)],
            &["b/x.fam:1 sees a.fam:1", "b/y.fam:1 sees a.fam:1"],
        ),
        (
            &[
                ("a/w.fam", PRIVATE_OF_ORDER),
                ("a/x.fam", PRIVATE),
                ("a/y.fam", PRIVATE_OF_ORDER),
                ("b.fam", F_OF_ORDER),
            ],
            &[
                "a/x.fam:1 sees a/w.fam:1",
                "a/y.fam:1 sees a/x.fam:1",
                "b.fam:1 sees a/x.fam:1",
            ],
        ),
    ];
    for (sources, expected) in rows {
        assert_eq!(clashes(sources), expected, "{sources:?}");
    }
}

/// Each function but the one with a `)` on its next line takes three lines, so the second is at line 4 and the third at line 7.
#[test]
fn functions_clash_unless_each_may_be_a_dot_function() {
    let rows: [(&[&str], &[&str]); 23] = [
        (&["function f()", "function f()"], &["x.fam:4 sees x.fam:1"]),
        (
            &["function f()", "function f(a: Order)"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (
            &["function f(a: Order)", "function f()"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (&["function f()", "function f(a"], &["x.fam:4 sees x.fam:1"]),
        (
            &["function f() ; x", "function f(a: Order)"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (
            &["function f( // x\n)", "function f(a: Order)"],
            &["x.fam:5 sees x.fam:1"],
        ),
        (&["function f(", "function f(a: Order)"], &[]),
        (&["function f()", "function f -> String"], &[]),
        (&["function f(a: Order)", "function f(a: Invoice)"], &[]),
        (&["function f(a: Order)", "function f(a: Order)"], &[]),
        (&["function f(a: Order)", "function f(a"], &[]),
        (
            &[
                "function f(a: Order)",
                "function f()",
                "function f(a: Invoice)",
            ],
            &["x.fam:4 sees x.fam:1", "x.fam:7 sees x.fam:4"],
        ),
        (
            &[
                "function f()",
                "function f(a: Order)",
                "function f(a: Invoice)",
            ],
            &["x.fam:4 sees x.fam:1", "x.fam:7 sees x.fam:1"],
        ),
        (
            &[
                "function f(a: Order)",
                "function f(a: Invoice)",
                "function f()",
            ],
            &["x.fam:7 sees x.fam:1"],
        ),
        (
            &["function f(a: Int)", "function f(a: String)"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (
            &["function f(a: Order)", "function f(a: Bool)"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (
            &["function f(a: Int, b: Order)", "function f(a: Order)"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (
            &["function f(a: Int", "function f(a: Order)"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (
            &["function f()", "function f(a: Int?)"],
            &["x.fam:4 sees x.fam:1"],
        ),
        (&["function f(a: Int?)", "function f(a: Order)"], &[]),
        (
            &["function f(a: Order, b: Int)", "function f(a: Invoice)"],
            &[],
        ),
        (&["function ()", "function ()"], &[]),
        (&["export function f()", "function f()"], &[]),
    ];
    for (functions, expected) in rows {
        let text = functions.join("\n{}\n\n") + "\n{}\n";
        assert_eq!(clashes(&[("x.fam", &text)]), expected, "{text}");
    }
}

#[test]
fn a_clash_is_at_the_later_function_in_the_order_of_paths() {
    assert_eq!(
        clashes(&[("b.fam", F), ("a.fam", &format!("{F}\n{F}"))]),
        ["a.fam:4 sees a.fam:1", "b.fam:1 sees a.fam:1"]
    );
}

#[test]
fn an_unknown_name_is_a_problem_only_when_every_declaration_is_known() {
    for (beside, all_read, expected) in [
        ("", true, &[Code::UnknownName][..]),
        ("", false, &[]),
        ("function ()\n{}\n", true, &[]),
        ("type A = Int\n", true, &[]),
        ("say hello\n", true, &[]),
        ("function in()\n{}\n", true, &[Code::UnknownName]),
    ] {
        for function in [
            "function f() -> Order\n{}\n",
            "function f(a: Order)\n{}\n",
            "function f() -> Int\n{\n    return y\n}\n",
        ] {
            let codes: Vec<_> = checked(&[("a.fam", function), ("b.fam", beside)], all_read)
                .iter()
                .map(Problem::code)
                .collect();
            assert_eq!(
                codes, expected,
                "{function:?} beside {beside:?}, all read: {all_read}"
            );
        }
    }
}

#[test]
fn a_broken_first_line_may_declare_any_name() {
    for (parameters, name, after, expected) in [
        ("(count)", "other", "", &[][..]),
        ("(a: Int), b: Int)", "b", "", &[]),
        ("(var count: Int)", "count", "", &[]),
        ("(a: Int", "b", "", &[]),
        ("(a: Int)", "b", " x", &[Code::UnknownName]),
    ] {
        let text = format!("function f{parameters} -> Int\n{{\n    return {name}\n}}{after}\n");
        let codes: Vec<_> = checked(&[("x.fam", &text)], true)
            .iter()
            .map(Problem::code)
            .collect();
        assert_eq!(codes, expected, "{text}");
    }
}

/// Such a function has no body, so no name in one shows it.
#[test]
fn a_function_cut_off_before_its_closing_parenthesis_is_broken() {
    for (text, broken) in [
        ("function f", true),
        ("function f(a: Int", true),
        ("function f(a: Int)", false),
    ] {
        let parse = parse("x.fam", text);
        let tree = &parse.tree;
        let function = tree.child(tree.root(), NodeKind::Function).unwrap();
        let signature = Signature::read(&parse, function, &mut Vec::new());
        assert_eq!(signature.broken, broken, "{text}");
    }
}

#[test]
fn a_function_gives_the_same_problems_whatever_is_checked_before_it() {
    let functions = [
        ("function a() -> Int\n{\n    let x = 1\n}\n", None),
        ("function b() -> Int\n{}\n", Some((Code::MissingReturn, 2))),
        (
            "function c() -> Int\n{\n    return \"a\"\n}\n",
            Some((Code::WrongType, 3)),
        ),
        ("function d( -> Int\n{\n    return \"a\"\n}\n", None),
        (
            "function e() -> Int\n{\n    return y\n}\n",
            Some((Code::UnknownName, 3)),
        ),
    ];
    for (first, of_first) in functions {
        for (second, of_second) in functions {
            if first == second {
                continue;
            }
            let found: Vec<_> = checked(&[("a.fam", first), ("b.fam", second)], true)
                .iter()
                .map(|problem| (problem.code(), problem.location().to_string()))
                .collect();
            let expected: Vec<_> = [("a.fam", of_first), ("b.fam", of_second)]
                .into_iter()
                .filter_map(|(path, problem)| {
                    problem.map(|(code, line)| (code, format!("{path}:{line}")))
                })
                .collect();
            assert_eq!(found, expected, "{first}{second}");
        }
    }
}
