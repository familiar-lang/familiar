use super::check;
use crate::problems::{Code, Problem, Report};
use crate::syntax::{Step, parse};

const F: &str = "function f()\n{}\n";

/// The problems of sources given as a path and a text.
fn checked(sources: &[(&str, &str)], all_read: bool) -> Vec<Problem> {
    let parses: Vec<_> = sources
        .iter()
        .map(|(path, text)| parse(path, text))
        .collect();
    check(&parses, all_read).problems
}

fn codes(sources: &[(&str, &str)], all_read: bool) -> Vec<Code> {
    let problems = checked(sources, all_read);
    problems.iter().map(Problem::code).collect()
}

/// The problem's place and the place it sees.
fn sees(problem: &Problem) -> String {
    format!("{} sees {}", problem.location(), problem.see().unwrap())
}

/// What each name clash sees, for sources given as a path and a text.
fn clashes(sources: &[(&str, &str)]) -> Vec<String> {
    checked(sources, true)
        .iter()
        .filter(|problem| problem.code() == Code::NameClash)
        .map(sees)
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
    let rows: [(&[&str], &[&str]); 22] = [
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
                "function f(a: Order)",
                "function f(a: Invoice)",
                "function f()",
            ],
            &["x.fam:7 sees x.fam:1"],
        ),
        (
            &["function f()", "function f(a: Int)", "function f(a: Order)"],
            &["x.fam:4 sees x.fam:1", "x.fam:7 sees x.fam:1"],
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
        (&["export function f()", "function f()"], &[]),
    ];
    for (functions, expected) in rows {
        let text = functions.join("\n{}\n\n") + "\n{}\n";
        assert_eq!(clashes(&[("x.fam", &text)]), expected, "{text}");
    }
}

#[test]
fn an_unknown_name_is_a_problem_only_when_every_declaration_is_known() {
    for (beside, all_read, expected) in [
        ("", true, &[Code::UnknownName][..]),
        ("", false, &[]),
        ("function ()\n{}\n", true, &[]),
        ("type A = Int\n", true, &[]),
        ("say hello\n", true, &[]),
        ("function h\n{}\n", true, &[]),
        ("function in()\n{}\n", true, &[Code::UnknownName]),
    ] {
        for function in [
            "function f() -> Order\n{}\n",
            "function f(a: Order)\n{}\n",
            "function f() -> Int\n{\n    return y\n}\n",
            "function f() -> Int\n{\n    return g()\n}\n",
            "function f()\n{\n    y = 1\n}\n",
        ] {
            assert_eq!(
                codes(&[("a.fam", function), ("b.fam", beside)], all_read),
                expected,
                "{function:?} beside {beside:?}, all read: {all_read}"
            );
        }
    }
}

#[test]
fn a_built_in_function_is_named_as_one_unless_the_project_has_its_own() {
    for name in ["min", "max", "abs"] {
        let call = format!("function f() -> Int\n{{\n    return {name}(1)\n}}\n");
        let own = format!("function {name}(a: Int, b: Int) -> Int\n{{\n    return a\n}}\n");
        let private = format!("private {own}");
        let broken = format!("private function {name}(a: Int -> Int\n{{\n    return a\n}}\n");
        let reason = format!("`{name}` is built in, and `fam` doesn't read it yet.");
        // The source that isn't read may declare a function of any name.
        for all_read in [true, false] {
            for sources in [
                &[("a.fam", call.as_str())][..],
                &[("a.fam", &call), ("b/x.fam", &private)],
                &[("a.fam", &call), ("b/x.fam", &broken)],
            ] {
                let problems = checked(sources, all_read);
                let found: Vec<_> = problems.iter().map(|p| (p.code(), p.reason())).collect();
                assert_eq!(
                    found,
                    [(Code::UnknownName, reason.as_str())],
                    "{sources:?}, all read: {all_read}"
                );
            }
            let beside = |function: &str| codes(&[("a.fam", &call), ("b.fam", function)], all_read);
            assert_eq!(beside(&own), [Code::ArgumentCount], "{name}");
            assert_eq!(beside(&broken), [], "{name}");
        }
    }
}

#[test]
fn a_call_means_the_function_that_its_own_folder_sees() {
    const VISIBLE: &str = "function f(a: Int) -> Int\n{\n    return a\n}\n";
    const PRIVATE: &str = "private function f(a: Int) -> Int\n{\n    return a\n}\n";
    const BROKEN: &str = "private function f(a: Int -> Int\n{\n    return a\n}\n";
    const G: &str = "function g() -> Int\n{\n    return f()\n}\n";
    // Each call is on a line of its own, so that its problem has a place of its own.
    const NESTED: &str = "function g() -> Int\n{\n    return f(\n        f(\"a\")\n    )\n}\n";
    let rows: [(&[_], &[&str]); 13] = [
        (
            &[("a/x.fam", PRIVATE), ("b/x.fam", PRIVATE), ("b/y.fam", G)],
            &["FAM0014 b/y.fam:3 sees b/x.fam:1"],
        ),
        (
            &[
                ("a/b/x.fam", PRIVATE),
                ("a/c/y.fam", G),
                ("b/x.fam", PRIVATE),
            ],
            &["FAM0014 a/c/y.fam:3 sees a/b/x.fam:1"],
        ),
        (
            &[("a/x.fam", PRIVATE), ("x.fam", PRIVATE), ("y.fam", G)],
            &["FAM0014 y.fam:3 sees x.fam:1"],
        ),
        (
            &[("a/y.fam", G), ("x.fam", VISIBLE)],
            &["FAM0014 a/y.fam:3 sees x.fam:1"],
        ),
        (
            &[("a/x.fam", PRIVATE), ("b/y.fam", G), ("x.fam", PRIVATE)],
            &["FAM0018 b/y.fam:3 sees x.fam:1"],
        ),
        (
            &[("a-b/x.fam", PRIVATE), ("a/x.fam", PRIVATE), ("c.fam", G)],
            &["FAM0018 c.fam:3 sees a/x.fam:1"],
        ),
        (
            &[
                ("a/x.fam", PRIVATE),
                ("a/y.fam", PRIVATE),
                ("b/x.fam", PRIVATE),
                ("c.fam", G),
            ],
            &["FAM0008 a/y.fam:1 sees a/x.fam:1"],
        ),
        (
            &[
                ("a/x.fam", PRIVATE),
                ("b/x.fam", PRIVATE),
                ("b/y.fam", PRIVATE),
                ("c.fam", G),
            ],
            &[
                "FAM0008 b/y.fam:1 sees b/x.fam:1",
                "FAM0018 c.fam:3 sees a/x.fam:1",
            ],
        ),
        (
            &[("a/x.fam", PRIVATE), ("b/x.fam", VISIBLE), ("c.fam", G)],
            &[
                "FAM0008 b/x.fam:1 sees a/x.fam:1",
                "FAM0014 c.fam:3 sees b/x.fam:1",
            ],
        ),
        (
            &[("a/x.fam", PRIVATE), ("c.fam", NESTED)],
            &[
                "FAM0018 c.fam:4 sees a/x.fam:1",
                "FAM0018 c.fam:3 sees a/x.fam:1",
            ],
        ),
        (
            &[("a/x.fam", BROKEN), ("b/x.fam", PRIVATE), ("c.fam", G)],
            &[],
        ),
        (
            &[("a/x.fam", PRIVATE), ("a/y.fam", G), ("b/x.fam", VISIBLE)],
            &["FAM0008 b/x.fam:1 sees a/x.fam:1"],
        ),
        (
            &[
                ("a/x.fam", PRIVATE),
                ("a/y.fam", PRIVATE),
                ("a/z.fam", G),
                ("b/x.fam", VISIBLE),
            ],
            &[
                "FAM0008 a/y.fam:1 sees a/x.fam:1",
                "FAM0008 b/x.fam:1 sees a/x.fam:1",
            ],
        ),
    ];
    for (sources, expected) in rows {
        let problems = checked(sources, true);
        let found: Vec<_> = problems
            .iter()
            .map(|problem| format!("{} {}", problem.code(), sees(problem)))
            .collect();
        assert_eq!(found, expected, "{sources:?}");
    }
}

#[test]
fn a_call_isnt_checked_when_a_function_of_the_name_has_no_parentheses() {
    const BROKEN: &str = "function label -> String\n{\n    return \"a\"\n}\n";
    const WHOLE: &str = "function label(count: Int) -> Int\n{\n    return count\n}\n";
    for (call, expected) in [
        ("label(1)", &[][..]),
        ("label()", &[]),
        ("label(\"a\")", &[]),
        ("label(count)", &[Code::UsedBeforeLet]),
        ("label(other)", &[]),
    ] {
        let caller =
            format!("function f() -> String\n{{\n    return {call}\n    let count = 1\n}}\n");
        for [first, second] in [[BROKEN, WHOLE], [WHOLE, BROKEN]] {
            let text = [first, second, &caller].join("\n");
            let apart = [("a.fam", first), ("b.fam", second), ("c.fam", &caller)];
            for sources in [&[("x.fam", text.as_str())][..], &apart] {
                assert_eq!(codes(sources, true), expected, "{sources:?}");
            }
        }
    }
}

/// The caller's folder may have a private function of its own in what wasn't read.
#[test]
fn a_call_to_another_folders_private_function_is_no_problem_when_a_source_isnt_read() {
    const PRIVATE: &str = "private function f(a: Int) -> Int\n{\n    return a\n}\n";
    const CALL: &str = "function g() -> Int\n{\n    return f()\n}\n";
    for (path, expected) in [("a/x.fam", &[][..]), ("b/x.fam", &[Code::ArgumentCount])] {
        let sources = [(path, PRIVATE), ("b/y.fam", CALL)];
        assert_eq!(codes(&sources, false), expected, "{path}");
    }
}

#[test]
fn a_call_that_isnt_checked_gives_no_type() {
    const G: &str = "function g() -> String\n{\n    return \"a\"\n}\n";
    const BODY: &str = "{\n    return g()\n}\n";
    let private = format!("private {G}");
    let broken = format!("function f() -> Int\nsay x\n{BODY}");
    assert_eq!(codes(&[("x.fam", &broken), ("y.fam", G)], true), []);
    let text = format!("function f(g: () -> Int)\n{BODY}");
    assert_eq!(codes(&[("x.fam", &text), ("y.fam", G)], true), []);
    let caller = format!("function f()\n{BODY}");
    let folders = [("a/x.fam", private.as_str()), ("b/y.fam", &caller)];
    assert_eq!(codes(&folders, true), [Code::PrivateName]);
}

/// A name that the code wrote goes in `names`, so the reason holds only its number.
#[test]
fn a_reason_holds_no_name_that_the_code_wrote() {
    const EMPTY: &str = "function emptyShelf()\n{}\n";
    // Not an `Int`, since the reason for a wrong argument holds the parameter's type, and `Int` is a name here.
    const ADD: &str = "function addBook(bookTitle: Bool) -> Int\n{\n    return 1\n}\n";
    const HIDDEN: &str = "private function hiddenBook()\n{}\n";
    let written = [
        "countBooks",
        "emptyShelf",
        "addBook",
        "bookTitle",
        "missingBook",
        "hiddenBook",
        "Int",
        "shelfSize",
        "bookTotal",
        "lentBook",
    ];
    for body in [
        "return emptyShelf()",
        "return addBook()",
        "return addBook(\"a\")",
        "return missingBook()",
        "return hiddenBook()",
        "return Int(1)",
        "let shelfSize = bookTotal\n    let bookTotal = 1\n    return shelfSize",
        "let bookTotal = 1\n    bookTotal = 2\n    return bookTotal",
        // Two tests below the function.
        "return 1\n}\n\ntest \"lentBook\" {\n    expect true\n}\n\ntest \"lentBook\" {\n    expect true",
    ] {
        let text = format!("function countBooks() -> Int\n{{\n    {body}\n}}\n");
        let sources = [
            ("a/w.fam", HIDDEN),
            ("x.fam", &text),
            ("y.fam", EMPTY),
            ("z.fam", ADD),
        ];
        let problems = checked(&sources, true);
        let reasons: Vec<_> = problems.iter().map(Problem::reason).collect();
        assert!(
            matches!(reasons[..], [reason] if reason.contains("`{0}`")
                && !written.iter().any(|name| reason.contains(name))),
            "{body}: {reasons:?}"
        );
    }
}

#[test]
fn a_tests_name_clashes_only_with_a_test_in_its_file() {
    const TEST: &str = "test \"hello\" {\n    expect true\n}\n";
    let beside_function = format!("function hello()\n{{}}\n\n{TEST}");
    let sources = [
        ("a/x.fam", TEST),
        ("b/x.fam", TEST),
        ("x.fam", &beside_function),
    ];
    assert_eq!(codes(&sources, true), []);
}

#[test]
fn a_call_to_a_parameter_that_may_be_a_function_is_no_problem() {
    for (parameters, call, expected) in [
        ("a: () -> Int", "a()", &[][..]),
        ("a: Int", "a()", &[Code::UnknownName]),
        // The parameter has the name of a function of the project.
        ("f: () -> Int", "f()", &[]),
        ("f: Int", "f()", &[Code::ArgumentCount]),
        ("a", "b()", &[]),
        ("a: Int", "b()", &[Code::UnknownName]),
        ("max: () -> Int", "max(1)", &[]),
        ("max: Int", "max(1)", &[Code::UnknownName]),
        ("a", "max(1)", &[]),
    ] {
        let text = format!("function f({parameters}) -> Int\n{{\n    return {call}\n}}\n");
        assert_eq!(codes(&[("x.fam", &text)], true), expected, "{text}");
    }
}

#[test]
fn a_broken_first_line_may_declare_any_name() {
    for (first_lines, name, after, expected) in [
        ("(count) -> Int", "other", "", &[][..]),
        ("(a: Int), b: Int) -> Int", "b", "", &[]),
        ("(var count: Int) -> Int", "count", "", &[]),
        ("(a: Int -> Int", "b", "", &[]),
        ("(a: Int) -> Int\nsay x", "b", "", &[]),
        ("(a: Int) -> Int?", "b", "", &[Code::UnknownName]),
        ("(a: Int) -> Int\nuses Clock", "b", "", &[Code::UnknownName]),
        ("(a: Int) -> Int", "b", " x", &[Code::UnknownName]),
    ] {
        let text = format!("function f{first_lines}\n{{\n    return {name}\n}}{after}\n");
        assert_eq!(codes(&[("x.fam", &text)], true), expected, "{text}");
    }
}

#[test]
fn a_function_gives_the_same_problems_whatever_is_checked_before_it() {
    let functions = [
        ("function a() -> Int\n{\n    var x = 1\n}\n", None),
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
        ("function f()\n{\n    let y = 1\n}\n", None),
        (
            "function g()\n{\n    y = 1\n    let y = 2\n}\n",
            Some((Code::UsedBeforeLet, 3)),
        ),
        (
            "function h(a: Bool)\n{\n    if a {\n        let y = 1\n    }\n    y = 2\n}\n",
            Some((Code::UnknownName, 6)),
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

#[test]
fn a_lost_or_doubled_token_gives_no_problem_from_checking() {
    const TICKET_PRICE: &str = r#"// What a ticket costs, in crowns.
function ticketPrice(row: String, age: Int) -> Int
{
    let isFront = rowNumber(row) == 1
    if isFront {
        if age < 18 {
            return 40
        } else {
            return lowest(lowest(120, 90), age)
        }
    } else {
        return 60
    }
}

function rowNumber(row: String) -> Int
{
    if row == "A" {
        return 1
    }

    return 2
}

function lowest(first: Int, second: Int) -> Int
{
    if first < second {
        return first
    }

    return second
}
"#;
    const SEATS: &str = "function seats(isOpen: Bool, isLate: Bool, count: Int) -> Int
{
    if isOpen {
        if isLate {
            let size = 1
            if count == size {
                return 2
            }

            if count < size {
                return count
            } else {
                return size
            }
        }

        let size = 2
        return size
    }

    return count
}
";
    let printed =
        |problems: [Vec<Problem>; 2]| Report::new(problems.into_iter().flatten().collect()).text();
    for source in [
        include_str!("../../tests/fam/cases/branches.fam"),
        TICKET_PRICE,
        SEATS,
    ] {
        let clean = parse("x.fam", source);
        let found = checked(&[("x.fam", source)], true);
        assert!(
            clean.problems.is_empty() && found.is_empty(),
            "{}{source}",
            printed([clean.problems, found])
        );
        let mut start = 0;
        for step in clean.tree.walk() {
            let Step::Token(_, token) = step else {
                continue;
            };
            let (above, rest) = source.split_at(start);
            let below = rest.strip_prefix(token).unwrap();
            start += token.len();
            for text in [
                format!("{above}{below}"),
                format!("{above}{token} {token}{below}"),
            ] {
                // The comma that a lost last argument leaves behind passes nothing, so the call is one argument short, with the comma and without it.
                let expected: &[Code] = if text.contains(", )") {
                    &[Code::ArgumentCount]
                } else {
                    &[]
                };
                let problems = parse("x.fam", &text).problems;
                let found = checked(&[("x.fam", &text)], true);
                let codes: Vec<_> = found.iter().map(Problem::code).collect();
                // A text that still parses may give any problem.
                assert!(
                    problems.is_empty() || codes == expected,
                    "{}{text}",
                    printed([problems, found])
                );
            }
        }
    }
}
