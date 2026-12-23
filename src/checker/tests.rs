use super::check;
use crate::problems::Code;
use crate::syntax::parse;

/// The place of each name clash and the place it sees, for sources given as a path and a text.
fn clashes(sources: &[(&str, &str)]) -> Vec<String> {
    let parses: Vec<_> = sources
        .iter()
        .map(|(path, text)| parse(path, text))
        .collect();
    check(&parses)
        .iter()
        .filter(|problem| problem.code() == Code::NameClash)
        .map(|problem| format!("{} sees {}", problem.location(), problem.see().unwrap()))
        .collect()
}

#[test]
fn private_functions_clash_only_where_one_folder_can_call_both() {
    const F: &str = "function f()\n{}\n";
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
    let rows: [(&[&str], &[&str]); 16] = [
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
    let f = "function f()\n{}\n";
    assert_eq!(
        clashes(&[("b.fam", f), ("a.fam", &format!("{f}\n{f}"))]),
        ["a.fam:4 sees a.fam:1", "b.fam:1 sees a.fam:1"]
    );
}
