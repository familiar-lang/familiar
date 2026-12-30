use crate::problems::Code::{NotADeclaration, Syntax, UnknownEscape};
use crate::problems::{Code, Position, Problem};
use crate::syntax::NodeKind::{
    self, Block, Body, Bool, Call, Comparison, Else, Expect, Function, If, Incomplete, Int, Let,
    Name, Parameter, Parameters, Reassignment, Return, ReturnType, Skipped, Test, Unread,
};
use crate::syntax::tests::{KEYWORDS, RESERVED};
use crate::syntax::{Parse, parse};
use crate::tests::files::FORMATTED;
use crate::tests::{PATH, at};

/// The reason for a statement that isn't read.
const NOT_READ: &str = "`fam` doesn't read this statement yet.";

const EXPRESSION_NOT_READ: &str = "`fam` doesn't read this expression yet.";

/// Every problem in a source's text has a position.
fn found(problems: &[Problem]) -> Vec<(Code, Position)> {
    problems
        .iter()
        .map(|problem| (problem.code(), problem.position().unwrap()))
        .collect()
}

/// Every node below the root, in the order of the text, each as its depth, its kind and its text, and the problems by position.
/// It also checks the tree with `Tree::check`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "the depth stays below the number of nodes"
)]
fn outline(text: &str) -> (Vec<(usize, NodeKind, String)>, Vec<Problem>) {
    let Parse {
        tree, mut problems, ..
    } = parse(PATH, text);
    tree.check(text);
    problems.sort_by_key(Problem::position);
    let mut nodes = Vec::new();
    let mut stack = vec![(0, tree.root())];
    while let Some((depth, id)) = stack.pop() {
        if depth > 0 {
            nodes.push((depth, tree.kind(id), tree.text_of(id)));
        }
        let children = tree.children(id).iter().rev();
        stack.extend(children.map(|&child| (depth + 1, child)));
    }
    (nodes, problems)
}

/// Asserts that `nodes` is every node that `outline` gives for `text`, and returns the problems that it gives.
fn assert_nodes(text: &str, nodes: &[(usize, NodeKind, &str)]) -> Vec<Problem> {
    let (found, problems) = outline(text);
    let found: Vec<_> = found
        .iter()
        .map(|(depth, kind, text)| (*depth, *kind, text.as_str()))
        .collect();
    assert_eq!(found, nodes, "{text:?}");
    problems
}

/// Asserts `nodes` as `assert_nodes` does, and that `problems` is every problem, in order of position, each a FAM0005 given as its position and its reason.
fn assert_parses(text: &str, nodes: &[(usize, NodeKind, &str)], problems: &[(Position, &str)]) {
    assert_problems(text, &assert_nodes(text, nodes), problems);
}

/// Asserts that `found`, the problems of `text`, are `problems`, given as for `assert_parses`.
fn assert_problems(text: &str, found: &[Problem], problems: &[(Position, &str)]) {
    let found: Vec<_> = found
        .iter()
        .map(|problem| {
            (
                problem.code(),
                problem.position().unwrap(),
                problem.reason(),
            )
        })
        .collect();
    let expected: Vec<_> = problems
        .iter()
        .map(|&(position, reason)| (Syntax, position, reason))
        .collect();
    assert_eq!(found, expected, "{text:?}");
}

/// Asserts that `text` is one function, down to its last line, and that `parts` is every node below it. `problems` is as for `assert_parses`.
fn assert_function(text: &str, parts: &[(usize, NodeKind, &str)], problems: &[(Position, &str)]) {
    let function = (1, Function, text.trim_end_matches(['\r', '\n']));
    assert_parses(text, &[&[function], parts].concat(), problems);
}

/// Puts `body` under the line `function f()`, and asserts that `statements` is every node below the body. `problems` is as for `assert_parses`.
fn assert_body(body: &str, statements: &[(usize, NodeKind, &str)], problems: &[(Position, &str)]) {
    let parts = [(2, Parameters, "()"), (2, Body, body)];
    assert_function(
        &format!("function f()\n{body}\n"),
        &[&parts, statements].concat(),
        problems,
    );
}

/// Asserts that `statement`, with `return "ok"` on the line below it, is one `Unread` that gives one problem, and that the `return` is read.
fn assert_one_unread(statement: &str) {
    assert_body(
        &format!("{{\n    {statement}\n    return \"ok\"\n}}"),
        &[
            (3, Unread, statement),
            (3, Return, "return \"ok\""),
            (4, NodeKind::String, "\"ok\""),
        ],
        &[(at(3, 5), NOT_READ)],
    );
}

#[test]
fn a_top_level_line_that_isnt_a_declaration_is_one_problem() {
    let problems = assert_nodes(
        "say hello\n\n// Says f.\nfunction f()\n{\n}\n",
        &[
            (1, Skipped, "say hello"),
            (1, Function, "// Says f.\nfunction f()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
        ],
    );
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))]);
    assert_eq!(problems[0].path(), PATH);
}

#[test]
fn lines_in_a_run_are_one_problem() {
    let problems = assert_nodes(
        "// above\nsay a\n\nsay b\n// x\nsay c\n// below\n",
        &[(1, Skipped, "say a\n\nsay b\n// x\nsay c")],
    );
    assert_eq!(found(&problems), [(NotADeclaration, at(2, 1))]);
}

#[test]
fn a_problem_sits_at_the_first_token_after_spaces_and_tabs() {
    let problems = assert_nodes(" \tsay hello\n", &[(1, Skipped, " \tsay hello")]);
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 3))]);
}

#[test]
fn a_byte_order_mark_doesnt_hide_the_first_declaration() {
    for declaration in ["function f()\n{\n}", "// c\nfunction f()\n{\n}"] {
        assert_parses(
            &format!("\u{feff}{declaration}\n"),
            &[
                (1, Function, declaration),
                (2, Parameters, "()"),
                (2, Body, "{\n}"),
            ],
            &[],
        );
    }
}

#[test]
fn an_empty_file_and_a_file_of_comments_are_clean() {
    for text in ["", "\n", " \t\n\n", "// a\n\n  // b\n", "\u{feff}// c"] {
        assert_parses(text, &[], &[]);
    }
}

#[test]
fn a_node_ends_at_its_last_line_with_code() {
    assert_parses(
        "function a()\n{\n}\n// after a\n\nfunction b()\n{\n}\n",
        &[
            (1, Function, "function a()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
            (1, Function, "function b()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
        ],
        &[],
    );
}

#[test]
fn a_comment_at_the_end_of_a_nodes_last_line_belongs_to_it() {
    assert_nodes(
        "say hello   // a note\n// below\n",
        &[(1, Skipped, "say hello   // a note")],
    );
}

#[test]
fn comments_directly_above_a_declaration_belong_to_it() {
    assert_nodes(
        "say hello\n// Says f.\nfunction f()\n{\n}\n",
        &[
            (1, Skipped, "say hello"),
            (1, Function, "// Says f.\nfunction f()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
        ],
    );
    assert_parses(
        "// Not its own.\n\n// Says f.\nfunction f()\n{\n}\n",
        &[
            (1, Function, "// Says f.\nfunction f()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
        ],
        &[],
    );
    assert_function(
        "// one\n// two\nfunction f()\n{\n}\n",
        &[(2, Parameters, "()"), (2, Body, "{\n}")],
        &[],
    );
    assert_nodes(
        "// above\nsay hello\nfunction f()\n{\n}\n",
        &[
            (1, Skipped, "say hello"),
            (1, Function, "function f()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
        ],
    );
    assert_parses(
        "// one\nfunction a() {}\nfunction b() {}",
        &[
            (1, Function, "// one\nfunction a() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
            (1, Function, "function b() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
        ],
        &[],
    );
}

#[test]
fn a_comment_inside_a_run_stays_in_the_run() {
    assert_nodes(
        "say a\n// x\nsay b\nfunction f()\n{\n}\n",
        &[
            (1, Skipped, "say a\n// x\nsay b"),
            (1, Function, "function f()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
        ],
    );
}

#[test]
fn a_last_line_without_a_line_break_is_read() {
    let problems = assert_nodes("say hello", &[(1, Skipped, "say hello")]);
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))]);
    assert_function(
        "function f()\n{\n}",
        &[(2, Parameters, "()"), (2, Body, "{\n}")],
        &[],
    );
}

#[test]
fn a_keyword_alone_ends_a_run() {
    let problems = assert_nodes(
        "say hello\nfunction (\n{\n}\n",
        &[
            (1, Skipped, "say hello"),
            (1, Function, "function (\n{\n}"),
            (2, Skipped, "(\n{\n}"),
        ],
    );
    assert_eq!(
        found(&problems),
        [(NotADeclaration, at(1, 1)), (Syntax, at(2, 10))]
    );
}

#[test]
fn other_first_tokens_are_not_declarations() {
    for (text, skipped) in [
        ("/* x */\n", "/* x */"),
        ("\u{feff}say hello\n", "say hello"),
    ] {
        let problems = assert_nodes(text, &[(1, Skipped, skipped)]);
        assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))], "{text:?}");
    }
}

#[test]
fn a_declaration_line_inside_a_block_comment_starts_no_line() {
    let comment = "/* old\nfunction hello() -> String\n*/";
    let problems = assert_nodes(&format!("{comment}\n"), &[(1, Skipped, comment)]);
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))]);
}

#[test]
fn a_comment_never_silences_a_problem() {
    let problems = assert_nodes(
        "// fam:ignore FAM0004\n// noqa\nsay x\n",
        &[(1, Skipped, "say x")],
    );
    assert_eq!(found(&problems), [(NotADeclaration, at(3, 1))]);
}

#[test]
fn hello_parses_as_a_function() {
    assert_function(
        FORMATTED,
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "-> String"),
            (2, Body, "{\n    return \"Hello, world!\"\n}"),
            (3, Return, "return \"Hello, world!\""),
            (4, NodeKind::String, "\"Hello, world!\""),
        ],
        &[],
    );
}

#[test]
fn the_opening_brace_may_end_the_first_line_or_follow_blank_and_comment_lines() {
    for text in [
        "function f() -> String {\n}\n",
        "function f() -> String\n{\n}\n",
        "function f() -> String // note\n\n// why\n\n{\n}\n",
    ] {
        assert_function(
            text,
            &[
                (2, Parameters, "()"),
                (2, ReturnType, "-> String"),
                (2, Body, "{\n}"),
            ],
            &[],
        );
    }
}

#[test]
fn a_private_function_and_one_with_no_arrow_parse() {
    assert_function(
        "private function f() -> String\n{\n}\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "-> String"),
            (2, Body, "{\n}"),
        ],
        &[],
    );
    assert_function(
        "function f()\n{\n}\n",
        &[(2, Parameters, "()"), (2, Body, "{\n}")],
        &[],
    );
}

#[test]
fn an_indented_declaration_line_starts_a_declaration() {
    for text in ["  function f() {}\n", "\tprivate \t function f() {}\n"] {
        assert_function(text, &[(2, Parameters, "()"), (2, Body, "{}")], &[]);
    }
    assert_parses(
        "  type A\n",
        &[(1, Unread, "  type A")],
        &[(at(1, 3), "`fam` doesn't read `type` declarations yet.")],
    );
    assert_parses(
        "  export type A\n",
        &[(1, Unread, "  export type A")],
        &[(at(1, 3), "`fam` doesn't read `export` yet.")],
    );
}

#[test]
fn spaces_line_breaks_and_comments_inside_the_parentheses_are_fine() {
    for parameters in ["( )", "(\n)", "( // none\n\n    // yet\n)"] {
        assert_function(
            &format!("function f {parameters}\n{{\n}}\n"),
            &[(2, Parameters, parameters), (2, Body, "{\n}")],
            &[],
        );
    }
}

#[test]
fn statements_end_at_a_line_break_a_brace_or_a_comment() {
    assert_body("{}", &[], &[]);
    assert_body("{\n}", &[], &[]);
    for body in [
        "{ return \"a\" }",
        "{\n    return \"a\" // note\n}",
        "{ // one\n\n    // two\n    return \"a\"\n    // three\n}",
    ] {
        assert_body(
            body,
            &[(3, Return, "return \"a\""), (4, NodeKind::String, "\"a\"")],
            &[],
        );
    }
    for body in ["{ return }", "{\n    return\n}", "{\n    return // note\n}"] {
        assert_body(body, &[(3, Return, "return")], &[]);
    }
    assert_body(
        "{\n    return\n    \"a\"\n}",
        &[(3, Return, "return"), (3, Skipped, "\"a\"")],
        &[(at(4, 5), "Expected a statement, found a string.")],
    );
    assert_function(
        "function f() -> String\n{\n    return \"a\"\n\n    return \"b\"\n}\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "-> String"),
            (2, Body, "{\n    return \"a\"\n\n    return \"b\"\n}"),
            (3, Return, "return \"a\""),
            (4, NodeKind::String, "\"a\""),
            (3, Return, "return \"b\""),
            (4, NodeKind::String, "\"b\""),
        ],
        &[],
    );
}

#[test]
fn a_token_after_a_statement_is_a_problem() {
    assert_body(
        "{\n    return \"a\" return \"b\"\n}",
        &[
            (3, Return, "return \"a\" return \"b\""),
            (4, Unread, "\"a\" return \"b\""),
            (5, NodeKind::String, "\"a\""),
        ],
        &[(
            at(3, 16),
            "Expected the end of the line, found a reserved word.",
        )],
    );
    assert_body(
        "{\n    return \"a\";\n\n}",
        &[
            (3, Return, "return \"a\";"),
            (4, Unread, "\"a\";"),
            (5, NodeKind::String, "\"a\""),
        ],
        &[(at(3, 15), "Expected the end of the line, found `;`.")],
    );
}

#[test]
fn a_statement_starts_with_a_word() {
    assert_body(
        "{\n    ; x\n}",
        &[(3, Skipped, "; x")],
        &[(at(3, 5), "Expected a statement, found `;`.")],
    );
}

#[test]
fn a_word_that_starts_no_statement_is_a_problem() {
    let reason = "Expected a statement, found a reserved word.";
    for statement in [
        "else {\n        return \"b\"\n    }",
        "in",
        "true",
        "false x",
        "none",
    ] {
        assert_body(
            &format!("{{\n    {statement}\n    return\n}}"),
            &[(3, Skipped, statement), (3, Return, "return")],
            &[(at(3, 5), reason)],
        );
    }
    let unclosed = (
        at(3, 12),
        "Expected the string's closing quote, found the end of the line.",
    );
    for (above, nodes, problems) in [
        ("return", &[(3, Return, "return")][..], &[][..]),
        (
            "return \"a\"",
            &[(3, Return, "return \"a\""), (4, NodeKind::String, "\"a\"")],
            &[],
        ),
        (
            "return \"a",
            &[(3, Return, "return \"a"), (4, Incomplete, "\"a")],
            &[unclosed],
        ),
    ] {
        assert_body(
            &format!("{{\n    {above}\n    else {{}}\n}}"),
            &[nodes, &[(3, Skipped, "else {}")]].concat(),
            &[problems, &[(at(4, 5), reason)]].concat(),
        );
    }
    for word in [
        "var",
        "fail",
        "for",
        "break",
        "continue",
        "match",
        "try",
        "unreachable",
    ] {
        assert_one_unread(word);
    }
}

#[test]
fn an_unclosed_string_is_an_incomplete_expression() {
    assert_body(
        "{\n    return \"a\n    return \"b\"\n}",
        &[
            (3, Return, "return \"a"),
            (4, Incomplete, "\"a"),
            (3, Return, "return \"b\""),
            (4, NodeKind::String, "\"b\""),
        ],
        &[(
            at(3, 12),
            "Expected the string's closing quote, found the end of the line.",
        )],
    );
}

/// Puts `list` between `function f` and ` -> Int`, over an empty body, and asserts that the list is read to its end and that `parameters` is every node in it. `problems` is as for `assert_parses`.
fn assert_list(list: &str, parameters: &[(usize, NodeKind, &str)], problems: &[(Position, &str)]) {
    let rest = [(2, ReturnType, "-> Int"), (2, Body, "{}")];
    assert_function(
        &format!("function f{list} -> Int\n{{}}\n"),
        &[&[(2, Parameters, list)], parameters, &rest].concat(),
        problems,
    );
}

/// Like `assert_list`, for a list that breaks off after `read`. The text from `rest` on is skipped, up to the body.
fn assert_broken_list(
    read: &str,
    rest: &str,
    parameters: &[(usize, NodeKind, &str)],
    problems: &[(Position, &str)],
) {
    let skipped = format!("{} -> Int", rest.trim_start());
    assert_function(
        &format!("function f{read}{rest} -> Int\n{{}}\n"),
        &[
            &[(2, Parameters, read)],
            parameters,
            &[(2, Skipped, &skipped), (2, Body, "{}")],
        ]
        .concat(),
        problems,
    );
}

#[test]
fn a_parameter_is_a_name_and_a_type() {
    for (list, parameters) in [
        ("(a: Int)", &[(3, Parameter, "a: Int")][..]),
        (
            "( a :Order,b: Int , type:T )",
            &[
                (3, Parameter, "a :Order"),
                (3, Parameter, "b: Int"),
                (3, Parameter, "type:T"),
            ],
        ),
        (
            "(\n    a\n    :\n    Int\n    ,\n    b: Bool\n)",
            &[
                (3, Parameter, "a\n    :\n    Int"),
                (3, Parameter, "b: Bool"),
            ],
        ),
    ] {
        assert_list(list, parameters, &[]);
    }
}

#[test]
fn a_reserved_word_is_a_parameters_name_only_with_a_colon_after_it() {
    for (list, expected) in [
        ("(in\n: Int)", &[(Code::ReservedWord, at(1, 12))][..]),
        (
            "(in // x\n: Int)",
            &[(Code::ReservedWord, at(1, 12)), (Syntax, at(1, 15))],
        ),
        (
            "(in:)",
            &[(Code::ReservedWord, at(1, 12)), (Syntax, at(1, 15))],
        ),
        ("(in)", &[(Syntax, at(1, 14))]),
        ("(in, b: Int)", &[(Syntax, at(1, 14))]),
    ] {
        let (_, problems) = outline(&format!("function f{list}\n{{}}\n"));
        assert_eq!(found(&problems), expected, "{list:?}");
    }
}

#[test]
fn a_parameter_that_breaks_off_ends_the_list() {
    let first = (3, Parameter, "a: Int");
    for (read, rest, parameters, reason) in [
        (
            "(a",
            ", b: Int)",
            &[(3, Parameter, "a")][..],
            "Expected `:` and the parameter's type, found `,`.",
        ),
        (
            "(a:",
            ")",
            &[(3, Parameter, "a:")],
            "Expected a type name, found `)`.",
        ),
        (
            "(a:",
            " 1)",
            &[(3, Parameter, "a:")],
            "Expected a type name, found a number.",
        ),
        (
            "(a:",
            " [Int])",
            &[(3, Parameter, "a:")],
            "Expected a type name, found an unknown character.",
        ),
        (
            "(a:",
            " match)",
            &[(3, Parameter, "a:")],
            "Expected a type name, found a reserved word.",
        ),
        (
            "(a: Int,",
            " , b: Int)",
            &[first],
            "Expected a parameter's name, found `,`.",
        ),
        (
            "(a: Int,",
            " ...b: Int)",
            &[first],
            "Expected a parameter's name, found an unknown character.",
        ),
        (
            "(a: Int",
            "; b: Int)",
            &[first],
            "Expected `,` or `)`, found `;`.",
        ),
        (
            "(a: Int",
            " -> b)",
            &[first],
            "Expected `,` or `)`, found `->`.",
        ),
        (
            "(a: Int",
            " b: Int)",
            &[first],
            "Expected `,` or `)`, found a name.",
        ),
        (
            "(a: Int",
            " 1)",
            &[first],
            "Expected `,` or `)`, found a number.",
        ),
        (
            "(a: Int",
            " === 1)",
            &[first],
            "Expected `,` or `)`, found `===`.",
        ),
        (
            "(a: Int",
            " /* x */, b: Int)",
            &[first],
            "Expected `,` or `)`, found a block comment.",
        ),
        (
            "(",
            ", a: Int)",
            &[],
            "Expected a parameter's name or `)`, found `,`.",
        ),
        (
            "(",
            "*args: Int)",
            &[],
            "Expected a parameter's name or `)`, found an unknown character.",
        ),
    ] {
        let spaces = rest.len() - rest.trim_start().len();
        let position = at(1, "function f".len() + read.len() + spaces + 1);
        assert_broken_list(read, rest, parameters, &[(position, reason)]);
    }
}

#[test]
fn a_block_in_the_rest_of_a_list_isnt_the_body() {
    let reason = "Expected `:` and the parameter's type, found `,`.";
    for rest in [
        ", b = {})",
        ",\n    { b, c })",
        ", b = () => {})",
        ", b = c({}))",
        ", b = [{ c: 1 }])",
        ", b: { c: Int })",
    ] {
        assert_broken_list("(a", rest, &[(3, Parameter, "a")], &[(at(1, 13), reason)]);
    }
}

#[test]
fn a_comment_beside_parameters_is_unread() {
    let reason = "`fam` doesn't read a comment beside parameters yet.";
    for (list, first, position) in [
        ("( // x\na: Int, b: Bool)", "a: Int", at(1, 13)),
        ("(a // x\n: Int, b: Bool)", "a // x\n: Int", at(1, 14)),
        ("(a: // x\nInt, b: Bool)", "a: // x\nInt", at(1, 15)),
        ("(a: Int // x\n, b: Bool)", "a: Int", at(1, 19)),
        ("(a: Int, // x\nb: Bool)", "a: Int", at(1, 20)),
        ("(a: Int, b: Bool // x\n)", "a: Int", at(1, 28)),
        ("(\n// x\na: Int, // y\n// z\nb: Bool)", "a: Int", at(2, 1)),
    ] {
        assert_list(
            list,
            &[(3, Parameter, first), (3, Parameter, "b: Bool")],
            &[(position, reason)],
        );
    }
    let no_type = "Expected `:` and the parameter's type, found `)`.";
    assert_broken_list(
        "( // x\ncount",
        ")",
        &[(3, Parameter, "count")],
        &[(at(1, 13), reason), (at(2, 6), no_type)],
    );
    assert_broken_list(
        "(a: Int, // x\nb",
        ")",
        &[(3, Parameter, "a: Int"), (3, Parameter, "b")],
        &[(at(1, 20), reason), (at(2, 2), no_type)],
    );
    // The comment is right above the token where the list breaks off.
    assert_function(
        "function f(count // x\n)\n{}\n",
        &[
            (2, Parameters, "(count"),
            (3, Parameter, "count"),
            (2, Skipped, ")"),
            (2, Body, "{}"),
        ],
        &[(at(2, 1), no_type)],
    );
}

#[test]
fn the_rest_of_a_type_is_unread_up_to_the_end_of_its_parameter() {
    let reason = "`fam` doesn't read this parameter yet.";
    for unread in [
        "?",
        ".B",
        "| B",
        "[\n    B,\n    C\n]",
        "[(B, C), D]",
        "[() -> B, C]",
        // Only a bracket's own closes it, and only the innermost open one.
        "([b), c])",
        "[b), c]",
        "(b], c)",
        "<b), c>",
        // A closing one that nothing opened is text.
        "] > b",
        // A block that is no body is taken whole.
        "<{ b: B, c: C }>",
        "<Int>=[]",
        "=> B",
        "| { b: B, c: C }",
    ] {
        let first = format!("a: A {unread}");
        assert_list(
            &format!("({first}, b: Int)"),
            &[
                (3, Parameter, &first),
                (4, Unread, unread),
                (3, Parameter, "b: Int"),
            ],
            &[(at(1, 17), reason)],
        );
    }
    assert_list(
        "(a: A\n    | B, b: Int)",
        &[
            (3, Parameter, "a: A\n    | B"),
            (4, Unread, "| B"),
            (3, Parameter, "b: Int"),
        ],
        &[(at(2, 5), reason)],
    );
}

#[test]
fn a_default_value_ends_with_its_parameter() {
    let reason = "A parameter has no default value. Pass the value at each call.";
    for value in [
        "= b ? 1 : 2",
        "= b <= 1",
        "= { b: { c: 1 }, d: 2 }",
        "= () => {}",
        "= [\n    1,\n    2\n]",
    ] {
        let first = format!("a: A {value}");
        assert_list(
            &format!("({first}, b: Int)"),
            &[
                (3, Parameter, &first),
                (4, Skipped, value),
                (3, Parameter, "b: Int"),
            ],
            &[(at(1, 17), reason)],
        );
    }
}

#[test]
fn a_comma_after_the_last_item_is_unread_and_the_list_closes() {
    let reason = "`fam` doesn't read a comma after the last item yet.";
    let first = (3, Parameter, "a: Int");
    for (list, column) in [("(a: Int,)", 18), ("(a: Int , )", 19), ("(a: Int,\n)", 18)] {
        assert_list(list, &[first], &[(at(1, column), reason)]);
    }
}

#[test]
fn a_return_type_that_isnt_one_name_is_unread() {
    let reason = "`fam` doesn't read this return type yet.";
    for (return_type, unread) in [
        ("-> A[Int]", "[Int]"),
        ("-> A?", "?"),
        ("-> A uses X", "uses X"),
        ("-> A /* b */", "/* b */"),
    ] {
        for end in ["\n{\n}", " // note\n{\n}", " {\n}"] {
            assert_function(
                &format!("function f() {return_type}{end}\n"),
                &[
                    (2, Parameters, "()"),
                    (2, ReturnType, return_type),
                    (3, Unread, unread),
                    (2, Body, "{\n}"),
                ],
                &[(at(1, return_type.find(unread).unwrap() + 14), reason)],
            );
        }
    }
    for (first_line, column) in [("-> A", 18), ("-> A // why", 19)] {
        let return_type = format!("{first_line}\n\n// more\n| B");
        assert_function(
            &format!("function f() {return_type}\n{{}}\n"),
            &[
                (2, Parameters, "()"),
                (2, ReturnType, &return_type),
                (3, Unread, "| B"),
                (2, Body, "{}"),
            ],
            &[(at(1, column), reason)],
        );
    }
}

#[test]
fn a_return_type_goes_on_inside_brackets() {
    for (return_type, unread, uses_line) in [
        ("-> Map[\n    A,\n    B\n]", "[\n    A,\n    B\n]", 5),
        ("-> Map(\n    A\n)", "(\n    A\n)", 4),
        ("-> A?", "?", 2),
        ("-> Map[\"a", "[\"a", 2),
    ] {
        assert_function(
            &format!("function f() {return_type}\nuses X\n{{\n}}\n"),
            &[
                (2, Parameters, "()"),
                (2, ReturnType, return_type),
                (3, Unread, unread),
                (2, Unread, "uses X"),
                (2, Body, "{\n}"),
            ],
            &[
                (
                    at(1, return_type.find(unread).unwrap() + 14),
                    "`fam` doesn't read this return type yet.",
                ),
                (at(uses_line, 1), "`fam` doesn't read header lines yet."),
            ],
        );
    }
}

#[test]
fn a_brace_inside_a_return_types_open_bracket_doesnt_close_it() {
    assert_function(
        "function f() -> T(a }\nx\n{\n}\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "-> T(a }\nx"),
            (3, Unread, "(a }\nx"),
            (2, Body, "{\n}"),
        ],
        &[(at(1, 18), "`fam` doesn't read this return type yet.")],
    );
}

#[test]
fn an_open_bracket_in_a_return_type_doesnt_hide_the_body() {
    assert_function(
        "function f() -> Map[A\n{\n}\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "-> Map[A"),
            (3, Unread, "[A"),
            (2, Body, "{\n}"),
        ],
        &[(at(1, 20), "`fam` doesn't read this return type yet.")],
    );
}

#[test]
fn a_type_that_starts_with_a_parenthesis_is_unread() {
    let reason = "`fam` doesn't read this parameter yet.";
    for unread in ["(Int) -> String", "((A | B)?) -> Int"] {
        let second = format!("b: {unread}");
        assert_list(
            &format!("(a: Int, {second}, c: Bool)"),
            &[
                (3, Parameter, "a: Int"),
                (3, Parameter, &second),
                (4, Unread, unread),
                (3, Parameter, "c: Bool"),
            ],
            &[(at(1, 23), reason)],
        );
    }
    let no_arrow = "Expected `,` or `)`, found `->`.";
    assert_function(
        "function f(a: () -> Int, b: Int -> String\n{\n}\n",
        &[
            (2, Parameters, "(a: () -> Int, b: Int"),
            (3, Parameter, "a: () -> Int"),
            (4, Unread, "() -> Int"),
            (3, Parameter, "b: Int"),
            (2, Skipped, "-> String"),
            (2, Body, "{\n}"),
        ],
        &[(at(1, 15), reason), (at(1, 33), no_arrow)],
    );
    assert_function(
        "function f(a: (Int -> String\n{\n}\n",
        &[
            (2, Parameters, "(a: (Int"),
            (3, Parameter, "a: (Int"),
            (4, Unread, "(Int"),
            (2, Skipped, "-> String"),
            (2, Body, "{\n}"),
        ],
        &[(at(1, 15), reason), (at(1, 20), no_arrow)],
    );
    assert_function(
        "function f(a: (Int\n{\n}\n",
        &[
            (2, Parameters, "(a: (Int"),
            (3, Parameter, "a: (Int"),
            (4, Unread, "(Int"),
            (2, Skipped, "{\n}"),
        ],
        &[
            (at(1, 15), reason),
            (at(2, 1), "Expected `,` or `)`, found `{`."),
        ],
    );
}

#[test]
fn a_body_ends_a_type_right_after_its_question_mark() {
    assert_function(
        "function f(a: Int?\n{\n}\n",
        &[
            (2, Parameters, "(a: Int?"),
            (3, Parameter, "a: Int?"),
            (4, Unread, "?"),
            (2, Skipped, "{\n}"),
        ],
        &[
            (at(1, 18), "`fam` doesn't read this parameter yet."),
            (at(2, 1), "Expected `,` or `)`, found `{`."),
        ],
    );
}

#[test]
fn header_lines_are_one_unread_block() {
    let reason = "`fam` doesn't read header lines yet.";
    for header in [
        "uses A,\n    B\nfails C // why",
        "fails A",
        "requires a",
        "ensures a",
        "uses A }",
    ] {
        assert_function(
            &format!("function f() -> String\n// why\n{header}\n\n{{\n}}\n"),
            &[
                (2, Parameters, "()"),
                (2, ReturnType, "-> String"),
                (2, Unread, header.trim_end_matches(" // why")),
                (2, Body, "{\n}"),
            ],
            &[(at(3, 1), reason)],
        );
    }
    assert_function(
        "function f() uses A {\n}\n",
        &[
            (2, Parameters, "()"),
            (2, Unread, "uses A"),
            (2, Body, "{\n}"),
        ],
        &[(at(1, 14), reason)],
    );
}

#[test]
fn header_lines_with_no_body_are_two_problems() {
    assert_function(
        "function f()\nuses A\n",
        &[(2, Parameters, "()"), (2, Unread, "uses A")],
        &[
            (at(2, 1), "`fam` doesn't read header lines yet."),
            (at(3, 1), "Expected `{`, found the end of the file."),
        ],
    );
}

#[test]
fn only_a_whole_word_starts_another_declarations_header_lines() {
    for (gap, position, expected) in [
        ("\n", at(2, 1), "Expected `{`, found a name."),
        (
            " ",
            at(1, 14),
            "Expected `->` and a type, or `{`, found a name.",
        ),
    ] {
        for word in ["audit", "where", "access", "caller", "gives"] {
            let text = format!("function f(){gap}{word} match a {{ 1 => b }}\n{{}}\n");
            let (_, problems) = outline(&text);
            assert_eq!(found(&problems), [(Code::HeaderLine, position)], "{word}");
            let reason = format!(
                "A function has no `{word}` line. Its header lines are `uses`, `fails`, `requires` and `ensures`."
            );
            assert_eq!(problems[0].reason(), reason);
        }
        for word in [
            "accessible",
            "Access",
            "limit",
            "path",
            "timeout",
            "target",
            "exits",
        ] {
            let skipped = format!("{word} a");
            assert_function(
                &format!("function f(){gap}{skipped}\n{{}}\n"),
                &[
                    (2, Parameters, "()"),
                    (2, Skipped, &skipped),
                    (2, Body, "{}"),
                ],
                &[(position, expected)],
            );
        }
    }
}

/// Asserts that `header`, under the line `function f()`, is one `Unread` with one problem, at its first word, and that the `{}` after it and `gap` is the body.
fn assert_header_lines(header: &str, gap: &str) {
    assert_function(
        &format!("function f()\n{header}{gap}{{}}\n"),
        &[(2, Parameters, "()"), (2, Unread, header), (2, Body, "{}")],
        &[(at(2, 1), "`fam` doesn't read header lines yet.")],
    );
}

#[test]
fn a_brace_in_a_header_line_doesnt_open_the_body() {
    for header in [
        "requires match a {\n    1 => b\n    else => c\n}",
        "requires match a {\n    1 => // why\n    {\n        return b\n    }\n}",
        "requires match a { 1 => b }\nensures match c { 1 => d }",
        "requires match match a { 1 => 2 } { 2 => b }",
        "requires match a { 1 => { if b { c } } }",
        "requires a.all(b => { return b })",
        "requires a.\n    match(b) == match c { 1 => d }",
        "requires !match a { 1 => b }",
    ] {
        assert_header_lines(header, " ");
    }
}

#[test]
fn a_header_line_that_breaks_off_doesnt_take_the_body() {
    for header in [
        "uses A,",
        "requires g(",
        "requires a =>",
        "requires match a",
    ] {
        for gap in ["\n", "\n    ", " // why\n"] {
            assert_header_lines(header, gap);
        }
    }
}

/// Asserts that `nodes` is every node in a `return` of `value`, that `problem` is the one problem, if any, and that the `return` on the line below is read.
fn assert_returned(
    value: &str,
    nodes: &[(usize, NodeKind, &str)],
    problem: Option<(Position, &str)>,
) {
    let statement = format!("return {value}");
    assert_body(
        &format!("{{\n    {statement}\n    return\n}}"),
        &[
            &[(3, Return, statement.as_str())],
            nodes,
            &[(3, Return, "return")],
        ]
        .concat(),
        problem.as_slice(),
    );
}

#[test]
fn a_return_holds_one_value() {
    for (value, kind) in [
        ("\"a\"", NodeKind::String),
        ("\"\"", NodeKind::String),
        ("42", Int),
        ("true", Bool),
        ("false", Bool),
        ("name", Name),
        ("with", Name),
    ] {
        assert_returned(value, &[(4, kind, value)], None);
    }
}

#[test]
fn an_expression_fam_doesnt_read_is_unread() {
    for form in [
        "+ a",
        "? a",
        "[1]",
        "!isOpen",
        ".5",
        "a.b",
        "a.",
        "1e-9",
        "1E5",
        "\"\"\"a\"\"\"",
        "\"\"\"a",
    ] {
        assert_returned(
            form,
            &[(4, Unread, form)],
            Some((at(3, 12), EXPRESSION_NOT_READ)),
        );
    }
    for (kind, value, rest) in [
        (Name, "a", " + 1"),
        (Name, "a", " * 2"),
        (Name, "a", " && b"),
        (Name, "a", " with (b: 1)"),
        (Name, "a", " ? 1 : 2"),
        (Name, "a", "?.b"),
        (Name, "a", " .b"),
        (Name, "a", "[0]"),
        (Int, "1", ".5"),
        (Int, "1", "(2)"),
        (Bool, "true", " + 1"),
        (NodeKind::String, "\"a\"", ".length"),
        (NodeKind::String, "\"a\"", " (1)"),
    ] {
        let spaces = rest.len() - rest.trim_start().len();
        let expression = format!("{value}{rest}");
        assert_returned(
            &expression,
            &[(4, Unread, &expression), (5, kind, value)],
            Some((at(3, 12 + value.len() + spaces), EXPRESSION_NOT_READ)),
        );
    }
}

#[test]
fn a_token_that_starts_no_value_is_a_problem() {
    for (text, found) in [
        ("'a'", "a single-quoted string"),
        ("/* a */", "a block comment"),
        ("in", "a reserved word"),
        ("if a {}", "a reserved word"),
        (";", "`;`"),
        ("->", "`->`"),
        (")", "`)`"),
        (", a", "`,`"),
        (": a", "`:`"),
        ("{}", "`{`"),
        ("=== 1", "`===`"),
        ("== 1", "a comparison operator"),
        ("= 1", "`=`"),
        ("=> 1", "`=>`"),
        ("$x", "an unknown character"),
    ] {
        let reason = format!("Expected a value, found {found}.");
        assert_returned(text, &[(4, Skipped, text)], Some((at(3, 12), &reason)));
    }
}

#[test]
fn a_use_of_a_reserved_word_given_as_a_name_is_no_second_problem() {
    fn reasons(problems: &[Problem]) -> Vec<&str> {
        problems.iter().map(Problem::reason).collect()
    }
    for word in RESERVED {
        let body = format!("-> Int\n{{\n    return {word}\n}}\n");
        let local = format!("-> Int\n{{\n    let {word} = 1\n    return {word}\n}}\n");
        for (first, problem) in [
            (
                format!("function f({word}: Int) {body}"),
                (Code::ReservedWord, at(1, 12)),
            ),
            (
                format!("function f({word}) {body}"),
                (Syntax, at(1, 12 + word.len())),
            ),
            (
                format!("function f() {local}"),
                (Code::ReservedWord, at(3, 9)),
            ),
        ] {
            let (first_nodes, first_problems) = outline(&first);
            assert_eq!(found(&first_problems), [problem], "{first}");
            let last = first_nodes.last();
            assert_eq!(last, Some(&(4, Incomplete, word.to_owned())));
            for name in ["g", ""] {
                let second = format!("function {name}() {body}");
                let (second_nodes, second_problems) = outline(&second);
                let (nodes, problems) = outline(&format!("{first}{second}"));
                assert_eq!(nodes, [first_nodes.clone(), second_nodes].concat());
                assert_eq!(
                    reasons(&problems),
                    [reasons(&first_problems), reasons(&second_problems)].concat(),
                    "{first}{second}"
                );
            }
        }
    }
}

#[test]
fn a_reserved_word_is_no_locals_name_when_its_let_breaks_off() {
    let value = "match a {\n        b => c\n    }";
    let last = format!("return {value}");
    assert_body(
        &format!("{{\n    let match\n    {last}\n}}"),
        &[
            (3, Skipped, "let match"),
            (3, Return, &last),
            (4, Unread, value),
        ],
        &[
            (
                at(3, 14),
                "Expected `=` and a value, found the end of the line.",
            ),
            (at(4, 12), EXPRESSION_NOT_READ),
        ],
    );
}

#[test]
fn a_reserved_word_given_as_a_functions_name_is_what_it_was_in_its_body() {
    for word in RESERVED {
        let body = |name| {
            let text = format!("function {name}()\n{{\n    return {word}\n}}\n");
            let (nodes, problems) = outline(&text);
            // The first node is the function, whose text has its name.
            let nodes: Vec<_> = nodes.into_iter().skip(1).collect();
            let mut problems = found(&problems);
            problems.retain(|&(code, _)| code == Syntax);
            (nodes, problems)
        };
        assert_eq!(body(word), body("f"), "{word}");
    }
}

#[test]
fn other_statements_are_unread() {
    for statement in ["var x = 1", "print(\"a\")", "returns \"a\""] {
        assert_body(
            &format!("{{\n    {statement}\n    return\n}}"),
            &[(3, Unread, statement), (3, Return, "return")],
            &[(at(3, 5), NOT_READ)],
        );
    }
}

#[test]
fn unread_text_ends_where_a_statement_does() {
    for end in ["}", " }", "\n}", " // note\n}"] {
        assert_body(
            &format!("{{ var x = 1{end}"),
            &[(3, Unread, "var x = 1")],
            &[(at(2, 3), NOT_READ)],
        );
    }
    assert_body(
        "{ return -1 }",
        &[(3, Return, "return -1"), (4, Unread, "-1")],
        &[(at(2, 10), EXPRESSION_NOT_READ)],
    );
}

#[test]
fn an_unread_statement_takes_its_whole_block() {
    let block = "for x in y { // why\n        return \"a\"\n    } else {\n        while ok {\n        }\n    }";
    assert_body(
        &format!("{{\n    {block}\n    return \"b\"\n}}"),
        &[
            (3, Unread, block),
            (3, Return, "return \"b\""),
            (4, NodeKind::String, "\"b\""),
        ],
        &[(at(3, 5), NOT_READ)],
    );
}

#[test]
fn braces_in_strings_and_comments_dont_count() {
    for (unread, after) in [
        ("f(\"{\")", ""),
        ("f('{')", ""),
        ("f(/* { */)", ""),
        ("f()", " // {"),
        ("f {\n    \"}\" // }\n    }", ""),
    ] {
        assert_body(
            &format!("{{\n    {unread}{after}\n    return\n}}"),
            &[(3, Unread, unread), (3, Return, "return")],
            &[(at(3, 5), NOT_READ)],
        );
    }
}

#[test]
fn a_line_break_inside_brackets_doesnt_end_an_unread_statement() {
    for statement in [
        "var x = g(\n        a,\n        [\n            b // why\n        ]\n    )",
        "var x = g('a'\n    )",
        "var x = g('a\n    )",
    ] {
        assert_one_unread(statement);
    }
}

#[test]
fn an_unread_statement_goes_on_after_a_comma_or_an_operator() {
    for text in [
        ",", "+", "-", "*", "/", "%", "=", "<", ">", "&", "|", "!", "?", ":", "==", "!=", "<=",
        ">=", "===", "=>", "&&",
    ] {
        assert_one_unread(&format!("var x = a {text}\n        b"));
        assert_one_unread(&format!(
            "var x = a {text} // why\n\n        // more\n        b"
        ));
    }
}

#[test]
fn text_that_isnt_read_goes_on_over_a_line_that_starts_with_an_else() {
    for statement in [
        "elif a {\n    }\n    else {\n    }",
        "elif a {\n    } // why\n\n    // more\n    else {\n    }",
        "elif a {\n    }\n    else if b {\n    }\n    else {\n    }",
    ] {
        assert_one_unread(statement);
    }
    for (lines, statements, problems) in [
        (
            "return -a\n    else {}",
            &[
                (3, Return, "return -a\n    else {}"),
                (4, Unread, "-a\n    else {}"),
            ][..],
            &[(at(3, 12), EXPRESSION_NOT_READ)][..],
        ),
        (
            "; x\n    else {}",
            &[(3, Skipped, "; x\n    else {}")],
            &[(at(3, 5), "Expected a statement, found `;`.")],
        ),
        (
            "return \"a\" x\n    else {}",
            &[
                (3, Return, "return \"a\" x\n    else {}"),
                (4, Unread, "\"a\" x\n    else {}"),
                (5, NodeKind::String, "\"a\""),
            ],
            &[(at(3, 16), "Expected the end of the line, found a name.")],
        ),
        (
            "else {}\n    else {}",
            &[(3, Skipped, "else {}\n    else {}")],
            &[(at(3, 5), "Expected a statement, found a reserved word.")],
        ),
        (
            "elif a {}\n    /* c */\n    else {}",
            &[
                (3, Unread, "elif a {}"),
                (3, Skipped, "/* c */\n    else {}"),
            ],
            &[
                (at(3, 5), NOT_READ),
                (at(4, 5), "Expected a statement, found a block comment."),
            ],
        ),
        (
            "elif a {}\n    elsewhere()",
            &[(3, Unread, "elif a {}"), (3, Unread, "elsewhere()")],
            &[(at(3, 5), NOT_READ), (at(4, 5), NOT_READ)],
        ),
    ] {
        assert_body(&format!("{{\n    {lines}\n}}"), statements, problems);
    }
    for word in ["in", "true", "false", "none"] {
        assert_body(
            &format!("{{\n    elif a {{}}\n    {word}\n}}"),
            &[(3, Unread, "elif a {}"), (3, Skipped, word)],
            &[
                (at(3, 5), NOT_READ),
                (at(4, 5), "Expected a statement, found a reserved word."),
            ],
        );
    }
}

#[test]
fn a_return_type_that_isnt_read_goes_on_over_an_else() {
    assert_function(
        "function f() -> A?\nelse x\n{}\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "-> A?\nelse x"),
            (3, Unread, "?\nelse x"),
            (2, Body, "{}"),
        ],
        &[(at(1, 18), "`fam` doesn't read this return type yet.")],
    );
}

/// Asserts that a returned `"a"` and `rest` after it are one `Unread` that gives one problem, and that the `return` on the line below is read.
fn assert_goes_on(rest: &str, position: Position, reason: &str) {
    let value = format!("\"a\"{rest}");
    let nodes = [(4, Unread, value.as_str()), (5, NodeKind::String, "\"a\"")];
    assert_returned(&value, &nodes, Some((position, reason)));
}

#[test]
fn a_value_goes_on_over_a_line_that_starts_with_an_operator() {
    let unknown = "Expected a statement, found an unknown character.";
    let comparison = "Expected a statement, found a comparison operator.";
    for (reason, lines) in [
        (
            EXPRESSION_NOT_READ,
            &[".b", "?.b", ".b\n        // why\n\n        .c\n        .d"][..],
        ),
        (
            unknown,
            &[
                "? 1\n        : 2",
                "? .b",
                "+ 1\n        + 2",
                "-1",
                "* 2",
                "/ 2",
                "% 2",
                "&& b",
                "|| b",
                "# b",
                "[1]",
            ],
        ),
        (comparison, &["< 2", "> 2", "!= 1", "== 1"]),
        ("Expected a statement, found `=`.", &["= 1"]),
        ("Expected a statement, found `=>`.", &["=> 2"]),
        ("Expected a statement, found `===`.", &["=== 1"]),
    ] {
        for line in lines {
            assert_goes_on(&format!("\n        {line}"), at(4, 9), reason);
        }
    }
    assert_goes_on(
        " // why\n\n        // more\n        .b",
        at(6, 9),
        EXPRESSION_NOT_READ,
    );
    assert_goes_on(" +\n        b", at(3, 16), EXPRESSION_NOT_READ);
    for (below, found) in [("(1)", "`(`"), ("\"b\"", "a string")] {
        assert_body(
            &format!("{{\n    return \"a\"\n    {below}\n}}"),
            &[
                (3, Return, "return \"a\""),
                (4, NodeKind::String, "\"a\""),
                (3, Skipped, below),
            ],
            &[(at(4, 5), &format!("Expected a statement, found {found}."))],
        );
    }
}

#[test]
fn a_dot_below_an_unclosed_string_is_a_problem_of_its_own() {
    assert_body(
        "{\n    return \"a\n        .b\n}",
        &[
            (3, Return, "return \"a"),
            (4, Incomplete, "\"a"),
            (3, Skipped, ".b"),
        ],
        &[
            (
                at(3, 12),
                "Expected the string's closing quote, found the end of the line.",
            ),
            (
                at(4, 9),
                "Expected a statement, found an unknown character.",
            ),
        ],
    );
}

#[test]
fn text_that_isnt_read_goes_on_over_a_line_that_starts_with_an_operator() {
    let no_name = "Expected the local's name, found the end of the line.";
    let no_equals = "Expected `=` and a value, found the end of the line.";
    for lines in ["+ b\n        + c", ".b", "= b", "=== b", "? 1\n        : 2"] {
        assert_one_unread(&format!("var x = a\n        {lines}"));
        for (above, column, reason) in [
            ("; x", 5, "Expected a statement, found `;`."),
            ("let", 8, no_name),
            ("let a", 10, no_equals),
        ] {
            let skipped = format!("{above}\n        {lines}");
            assert_body(
                &format!("{{\n    {skipped}\n    return\n}}"),
                &[(3, Skipped, &skipped), (3, Return, "return")],
                &[(at(3, column), reason)],
            );
        }
    }
    assert_body(
        "{\n    var x = a\n        , b\n    return\n}",
        &[
            (3, Unread, "var x = a"),
            (3, Skipped, ", b"),
            (3, Return, "return"),
        ],
        &[
            (at(3, 5), NOT_READ),
            (at(4, 9), "Expected a statement, found `,`."),
        ],
    );
}

#[test]
fn other_ends_of_a_line_end_the_statement() {
    for statement in [
        "var x = a;",
        "var x = a.",
        "var x = a ->",
        "var x = a /* c */",
        "var x = a + /* c */",
        "var x = \"a +",
    ] {
        assert_one_unread(statement);
    }
}

#[test]
fn a_block_inside_brackets_starts_fresh() {
    for statement in [
        "g(x => {\n        h(\n    })",
        "g(x => {\n        \"a\n    }\n    )",
    ] {
        assert_one_unread(statement);
    }
}

#[test]
fn an_open_bracket_doesnt_hide_the_end_of_the_body() {
    assert_parses(
        "function f()\n{\n    g(a\n}\nfunction h() {}\n",
        &[
            (1, Function, "function f()\n{\n    g(a\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n    g(a\n}"),
            (3, Unread, "g(a"),
            (1, Function, "function h() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
        ],
        &[(at(3, 5), NOT_READ)],
    );
}

#[test]
fn an_unclosed_string_in_brackets_ends_its_statement() {
    for statement in ["var x = g(\"a", "var x = [\"a", "var x = g([\"a"] {
        assert_one_unread(statement);
    }
}

#[test]
fn what_a_return_holds_goes_on_over_lines() {
    let call = "-g(\n        a\n    )";
    let nodes = [(4, Unread, call)];
    assert_returned(call, &nodes, Some((at(3, 12), EXPRESSION_NOT_READ)));
    let parentheses = "(\n        a\n    )";
    let nodes = [(4, Unread, parentheses)];
    assert_returned(parentheses, &nodes, Some((at(3, 12), EXPRESSION_NOT_READ)));
}

#[test]
fn a_call_holds_its_arguments() {
    for (call, nodes) in [
        ("g()", &[(4, Call, "g()")][..]),
        ("with(a)", &[(4, Call, "with(a)"), (5, Name, "a")]),
        ("g ( )", &[(4, Call, "g ( )")]),
        ("g(\n    )", &[(4, Call, "g(\n    )")]),
        (
            "g(1, \"a\", true, b)",
            &[
                (4, Call, "g(1, \"a\", true, b)"),
                (5, Int, "1"),
                (5, NodeKind::String, "\"a\""),
                (5, Bool, "true"),
                (5, Name, "b"),
            ],
        ),
        (
            "g(h(a), k(m()), b)",
            &[
                (4, Call, "g(h(a), k(m()), b)"),
                (5, Call, "h(a)"),
                (6, Name, "a"),
                (5, Call, "k(m())"),
                (6, Call, "m()"),
                (5, Name, "b"),
            ],
        ),
        (
            "g(\n        a\n        ,\n\n        h(b\n        )\n    )",
            &[
                (
                    4,
                    Call,
                    "g(\n        a\n        ,\n\n        h(b\n        )\n    )",
                ),
                (5, Name, "a"),
                (5, Call, "h(b\n        )"),
                (6, Name, "b"),
            ],
        ),
    ] {
        assert_returned(call, nodes, None);
    }
    let comma = "`fam` doesn't read a comma after the last item yet.";
    let comment = "`fam` doesn't read a comment inside an expression yet.";
    for (call, position, reason) in [
        ("g(a,)", at(3, 15), comma),
        ("g(a\n        ,\n    )", at(4, 9), comma),
        ("g( // x\n        a)", at(3, 15), comment),
        ("g(\n        // x\n        a // y\n    )", at(4, 9), comment),
    ] {
        let nodes = [(4, Call, call), (5, Name, "a")];
        assert_returned(call, &nodes, Some((position, reason)));
    }
    let call = "g(h( // x\n        ), // y\n        k())";
    let nodes = [
        (4, Call, call),
        (5, Call, "h( // x\n        )"),
        (5, Call, "k()"),
    ];
    assert_returned(call, &nodes, Some((at(3, 17), comment)));
}

#[test]
fn a_call_that_breaks_off_is_incomplete() {
    let no_value = "Expected a value, found `}`.";
    let no_end = "Expected `,` or `)`, found `}`.";
    for (body, nodes, problem) in [
        (
            "{\n    return g(\n}",
            &[(3, Return, "return g("), (4, Incomplete, "g(")][..],
            (at(4, 1), no_value),
        ),
        (
            "{\n    return g(1, // x\n\n}",
            &[
                (3, Return, "return g(1,"),
                (4, Incomplete, "g(1,"),
                (5, Int, "1"),
            ],
            (at(5, 1), no_value),
        ),
        (
            "{\n    return g(h(1), a // x\n}",
            &[
                (3, Return, "return g(h(1), a"),
                (4, Incomplete, "g(h(1), a"),
                (5, Call, "h(1)"),
                (6, Int, "1"),
                (5, Name, "a"),
            ],
            (at(4, 1), no_end),
        ),
        (
            "{ return g(h(a }",
            &[
                (3, Return, "return g(h(a"),
                (4, Incomplete, "g(h(a"),
                (5, Incomplete, "h(a"),
                (6, Name, "a"),
            ],
            (at(2, 16), no_end),
        ),
        // The missing `)` may go anywhere in the last argument.
        (
            "{\n    return g(a, h(1) == b\n}",
            &[
                (3, Return, "return g(a, h(1) == b"),
                (4, Incomplete, "g(a, h(1) == b"),
                (5, Name, "a"),
                (5, Incomplete, "h(1) == b"),
                (6, Incomplete, "h(1)"),
                (7, Int, "1"),
                (6, Name, "b"),
            ],
            (at(4, 1), no_end),
        ),
        // The text up to the `}` of the body is taken.
        (
            "{\n    return g(a\n    return b\n    return c\n}",
            &[
                (3, Return, "return g(a\n    return b\n    return c"),
                (4, Incomplete, "g(a\n    return b\n    return c"),
                (5, Name, "a"),
                (5, Skipped, "return b\n    return c"),
            ],
            (at(4, 5), "Expected `,` or `)`, found a reserved word."),
        ),
        (
            "{\n    return g(h(a\n    return b\n}",
            &[
                (3, Return, "return g(h(a\n    return b"),
                (4, Incomplete, "g(h(a\n    return b"),
                (5, Incomplete, "h(a\n    return b"),
                (6, Name, "a"),
                (6, Skipped, "return b"),
            ],
            (at(4, 5), "Expected `,` or `)`, found a reserved word."),
        ),
    ] {
        assert_body(body, nodes, &[problem]);
    }
    assert_cut_off(
        "function f()\n{\n    return g(a\n",
        &[
            (2, Parameters, "()"),
            (2, Body, "{\n    return g(a"),
            (3, Return, "return g(a"),
            (4, Incomplete, "g(a"),
            (5, Name, "a"),
        ],
        &[(
            at(2, 1),
            "Expected `}` to close the body, found a declaration line.",
        )],
        Some("`,` or `)`"),
    );
}

#[test]
fn a_call_that_the_end_of_the_file_breaks_off_is_incomplete() {
    let no_brace = "Expected `}` to close the body, found the end of the file.";
    assert_body(
        "{\n    return g(h(",
        &[
            (3, Return, "return g(h("),
            (4, Incomplete, "g(h("),
            (5, Incomplete, "h("),
        ],
        &[
            (at(2, 1), no_brace),
            (at(4, 1), "Expected a value, found the end of the file."),
        ],
    );
    // No line break comes before the end of the file.
    assert_function(
        "function f()\n{ return g(a",
        &[
            (2, Parameters, "()"),
            (2, Body, "{ return g(a"),
            (3, Return, "return g(a"),
            (4, Incomplete, "g(a"),
            (5, Name, "a"),
        ],
        &[
            (at(2, 1), no_brace),
            (at(2, 13), "Expected `,` or `)`, found the end of the file."),
        ],
    );
}

/// The string takes the rest of its line, which may hold the `)` and the `}`.
#[test]
fn an_unclosed_string_ends_the_calls_around_it() {
    let no_quote = "Expected the string's closing quote, found the end of the line.";
    for (body, nodes, problem) in [
        (
            "{\n    return g(h(\"a))\n    return\n}",
            &[
                (3, Return, "return g(h(\"a))"),
                (4, Incomplete, "g(h(\"a))"),
                (5, Incomplete, "h(\"a))"),
                (6, Incomplete, "\"a))"),
                (3, Return, "return"),
            ][..],
            (at(3, 16), no_quote),
        ),
        (
            "{ return g(-\"a) }",
            &[
                (3, Return, "return g(-\"a) }"),
                (4, Incomplete, "g(-\"a) }"),
                (5, Unread, "-\"a) }"),
            ],
            (at(2, 12), EXPRESSION_NOT_READ),
        ),
    ] {
        assert_body(body, nodes, &[problem]);
    }
}

#[test]
fn what_a_call_doesnt_read_ends_where_the_statement_does() {
    for (call, text, position) in [
        ("g(-1)", "-1)", at(3, 14)),
        ("g(-1) x", "-1) x", at(3, 14)),
        ("g(-1)\n        .b", "-1)\n        .b", at(3, 14)),
        ("g(-h(1))", "-h(1))", at(3, 14)),
        ("g(-\"a", "-\"a", at(3, 14)),
        ("g(x.y)", "x.y)", at(3, 14)),
        ("g(match a { b => c })", "match a { b => c })", at(3, 14)),
        ("g(b: 1)", "b: 1)", at(3, 14)),
        ("g(b\n        : 1)", "b\n        : 1)", at(3, 14)),
        ("g(\n        -1\n    )", "-1\n    )", at(4, 9)),
        // A comment right above it isn't above any code that is read.
        ("g( // x\n        -1)", "-1)", at(4, 9)),
    ] {
        let nodes = [(4, Incomplete, call), (5, Unread, text)];
        assert_returned(call, &nodes, Some((position, EXPRESSION_NOT_READ)));
    }
    let call = "g(\n        h(a, k(\n            -1\n        )\n    ), b)";
    let inner = "h(a, k(\n            -1\n        )\n    ), b)";
    let innermost = "k(\n            -1\n        )\n    ), b)";
    assert_returned(
        call,
        &[
            (4, Incomplete, call),
            (5, Incomplete, inner),
            (6, Name, "a"),
            (6, Incomplete, innermost),
            (7, Unread, "-1\n        )\n    ), b)"),
        ],
        Some((at(5, 13), EXPRESSION_NOT_READ)),
    );
    for (skipped, found) in [(", b)", "`,`"), ("{ b: 1 })", "`{`")] {
        let call = format!("g({skipped}");
        assert_returned(
            &call,
            &[(4, Incomplete, &call), (5, Skipped, skipped)],
            Some((at(3, 14), &format!("Expected a value, found {found}."))),
        );
    }
}

#[test]
fn a_value_goes_into_the_unread_text_that_goes_on_from_it() {
    let expected = |found| format!("Expected `,` or `)`, found {found}.");
    let name = expected("a name");
    let unknown = expected("an unknown character");
    let equals = expected("`=`");
    for (rest, position, reason) in [
        (" + 1", at(3, 16), EXPRESSION_NOT_READ),
        (" b", at(3, 16), &name),
        (" # b", at(3, 16), &unknown),
        ("\n        + 1", at(4, 9), EXPRESSION_NOT_READ),
        ("\n        .b", at(4, 9), EXPRESSION_NOT_READ),
        ("\n        (1)", at(4, 9), EXPRESSION_NOT_READ),
        ("\n        with (b: 1)", at(4, 9), EXPRESSION_NOT_READ),
        ("\n        # b", at(4, 9), &unknown),
        ("\n        = b", at(4, 9), &equals),
        ("\n        { b }", at(4, 9), &expected("`{`")),
        (" => b", at(3, 16), EXPRESSION_NOT_READ),
        ("\n        => b", at(4, 9), EXPRESSION_NOT_READ),
    ] {
        let call = format!("g(1{rest})");
        assert_returned(
            &call,
            &[
                (4, Incomplete, &call),
                (5, Unread, &format!("1{rest})")),
                (6, Int, "1"),
            ],
            Some((position, reason)),
        );
    }
    let nodes = [
        (4, Incomplete, "g(h(1).b)"),
        (5, Unread, "h(1).b)"),
        (6, Call, "h(1)"),
        (7, Int, "1"),
    ];
    assert_returned("g(h(1).b)", &nodes, Some((at(3, 18), EXPRESSION_NOT_READ)));
    let nodes = [
        (4, Incomplete, "g(a\n        (1))"),
        (5, Unread, "a\n        (1))"),
        (6, Name, "a"),
    ];
    assert_returned(
        "g(a\n        (1))",
        &nodes,
        Some((at(4, 9), EXPRESSION_NOT_READ)),
    );
    // A name after an operator isn't the name of an argument.
    let nodes = [
        (4, Incomplete, "g(a == b: 1)"),
        (5, Unread, "a == b: 1)"),
        (6, Comparison, "a == b"),
        (7, Name, "a"),
        (7, Name, "b"),
    ];
    assert_returned("g(a == b: 1)", &nodes, Some((at(3, 20), &expected("`:`"))));
    // Any other text below the value is most likely the next statement.
    for (below, found) in [("b)", "a name"), (": b)", "`:`")] {
        let call = format!("g(1\n        {below}");
        assert_returned(
            &call,
            &[(4, Incomplete, &call), (5, Int, "1"), (5, Skipped, below)],
            Some((at(4, 9), &expected(found))),
        );
    }
}

#[test]
fn a_comparison_holds_two_values() {
    for (value, nodes) in [
        (
            "a == 1",
            &[(4, Comparison, "a == 1"), (5, Name, "a"), (5, Int, "1")][..],
        ),
        (
            "a ==\n\n        b",
            &[
                (4, Comparison, "a ==\n\n        b"),
                (5, Name, "a"),
                (5, Name, "b"),
            ],
        ),
        (
            "g(a\n        != b, c) < h(d > 1)",
            &[
                (4, Comparison, "g(a\n        != b, c) < h(d > 1)"),
                (5, Call, "g(a\n        != b, c)"),
                (6, Comparison, "a\n        != b"),
                (7, Name, "a"),
                (7, Name, "b"),
                (6, Name, "c"),
                (5, Call, "h(d > 1)"),
                (6, Comparison, "d > 1"),
                (7, Name, "d"),
                (7, Int, "1"),
            ],
        ),
    ] {
        assert_returned(value, nodes, None);
    }
}

#[test]
fn a_comparison_that_breaks_off_is_incomplete() {
    assert_body(
        "{\n    return a ==\n}",
        &[
            (3, Return, "return a =="),
            (4, Incomplete, "a =="),
            (5, Name, "a"),
        ],
        &[(at(4, 1), "Expected a value, found `}`.")],
    );
    assert_returned(
        "a == -1",
        &[
            (4, Incomplete, "a == -1"),
            (5, Name, "a"),
            (5, Unread, "-1"),
        ],
        Some((at(3, 17), EXPRESSION_NOT_READ)),
    );
    assert_returned(
        "g(a == -1)",
        &[
            (4, Incomplete, "g(a == -1)"),
            (5, Incomplete, "a == -1)"),
            (6, Name, "a"),
            (6, Unread, "-1)"),
        ],
        Some((at(3, 19), EXPRESSION_NOT_READ)),
    );
}

#[test]
fn a_second_comparison_is_unread_with_the_first_in_it() {
    assert_returned(
        "a < b < c",
        &[
            (4, Unread, "a < b < c"),
            (5, Comparison, "a < b"),
            (6, Name, "a"),
            (6, Name, "b"),
        ],
        Some((at(3, 18), EXPRESSION_NOT_READ)),
    );
    let call = "g(a < b\n        < c)";
    assert_returned(
        call,
        &[
            (4, Incomplete, call),
            (5, Unread, "a < b\n        < c)"),
            (6, Comparison, "a < b"),
            (7, Name, "a"),
            (7, Name, "b"),
        ],
        Some((at(4, 9), EXPRESSION_NOT_READ)),
    );
}

#[test]
fn a_value_may_start_below_its_equals() {
    let comment = "`fam` doesn't read a comment inside an expression yet.";
    let word = "Expected a value, found a reserved word.";
    for (kind, start) in [(Let, "let a ="), (Reassignment, "a =")] {
        let after = at(3, 6 + start.len());
        for (gap, value_kind, value, problem) in [
            ("\n        ", Int, "1", None),
            ("\n\n    \n        ", Int, "1", None),
            ("\n    ", Skipped, "return a", Some((at(4, 5), word))),
            ("\n    ", Skipped, "let b = 2", Some((at(4, 5), word))),
            (" // why\n        ", Int, "1", Some((after, comment))),
            (
                " // why\n        ",
                Unread,
                "-1",
                Some((at(4, 9), EXPRESSION_NOT_READ)),
            ),
        ] {
            let statement = format!("{start}{gap}{value}");
            assert_body(
                &format!("{{\n    {statement}\n    return\n}}"),
                &[
                    (3, kind, &statement),
                    (4, value_kind, value),
                    (3, Return, "return"),
                ],
                problem.as_slice(),
            );
        }
        for gap in ["", " // why"] {
            assert_body(
                &format!("{{\n    {start}{gap}\n}}"),
                &[(3, kind, start)],
                &[(at(4, 1), "Expected a value, found `}`.")],
            );
        }
    }
}

#[test]
fn a_let_that_breaks_off_before_its_value_is_skipped_whole() {
    for (statement, column, reason) in [
        (
            "let",
            8,
            "Expected the local's name, found the end of the line.",
        ),
        ("let 1 = 2", 9, "Expected the local's name, found a number."),
        (
            "let a",
            10,
            "Expected `=` and a value, found the end of the line.",
        ),
        (
            "let mut a = 0",
            13,
            "Expected `=` and a value, found a name.",
        ),
    ] {
        assert_body(
            &format!("{{\n    {statement}\n    return\n}}"),
            &[(3, Skipped, statement), (3, Return, "return")],
            &[(at(3, column), reason)],
        );
    }
}

#[test]
fn a_let_that_isnt_read_goes_on_over_lines() {
    let dropped = "let _ = a\n        .b()";
    assert_body(
        &format!("{{\n    {dropped}\n    return\n}}"),
        &[(3, Unread, dropped), (3, Return, "return")],
        &[(at(3, 5), "`fam` doesn't read `let _` yet.")],
    );
    for typed in [": Int =\n        1", ": Int\n        = 1"] {
        let statement = format!("let a{typed}");
        assert_body(
            &format!("{{\n    {statement}\n    return\n}}"),
            &[
                (3, Let, &statement),
                (4, Unread, typed),
                (3, Return, "return"),
            ],
            &[(at(3, 10), "`fam` doesn't read a `let` with a type yet.")],
        );
    }
}

#[test]
fn only_an_equals_right_after_a_name_gives_a_new_value() {
    for statement in ["a\n        = 1", "a += 1", "a == 1", "match = 1"] {
        assert_one_unread(statement);
    }
}

#[test]
fn an_if_holds_each_condition_and_block() {
    let statement = "if a {\n        return 1\n    } else if b == 1 {} else if c {} else {\n        return\n    }";
    assert_body(
        &format!("{{\n    {statement}\n    if d {{ if e {{}} }}\n    return\n}}"),
        &[
            (3, If, statement),
            (4, Name, "a"),
            (4, Block, "{\n        return 1\n    }"),
            (5, Return, "return 1"),
            (6, Int, "1"),
            (4, Comparison, "b == 1"),
            (5, Name, "b"),
            (5, Int, "1"),
            (4, Block, "{}"),
            (4, Name, "c"),
            (4, Block, "{}"),
            (4, Else, "{\n        return\n    }"),
            (5, Return, "return"),
            (3, If, "if d { if e {} }"),
            (4, Name, "d"),
            (4, Block, "{ if e {} }"),
            (5, If, "if e {}"),
            (6, Name, "e"),
            (6, Block, "{}"),
            (3, Return, "return"),
        ],
        &[],
    );
}

#[test]
fn an_if_ends_with_its_else() {
    let line_end = |found| format!("Expected the end of the line, found {found}.");
    let block = (4, Block, "{}");
    let last = (4, Else, "{}");
    for (start, parts, rest, position, reason) in [
        (
            "if a {} else {}",
            &[block, last][..],
            " else {}",
            at(3, 21),
            line_end("a reserved word"),
        ),
        (
            "if a {} else {}",
            &[block, last],
            " else if b {\n    } else {}",
            at(3, 21),
            line_end("a reserved word"),
        ),
        // Any other text after a block or an `else` ends it too.
        ("if a {}", &[block], " b {}", at(3, 13), line_end("a name")),
        (
            "if a {} else",
            &[block],
            " b {\n    }\n    else {}",
            at(3, 18),
            "Expected `{`, found a name.".to_owned(),
        ),
    ] {
        let statement = format!("{start}{rest}");
        let mut nodes = vec![(3, If, statement.as_str()), (4, Name, "a")];
        nodes.extend(parts);
        nodes.push((4, Skipped, rest.trim_start()));
        nodes.push((3, Return, "return"));
        assert_body(
            &format!("{{\n    {statement}\n    return\n}}"),
            &nodes,
            &[(position, &reason)],
        );
    }
    assert_body(
        "{\n    if a {} else {}\n    else {}\n}",
        &[
            (3, If, "if a {} else {}"),
            (4, Name, "a"),
            block,
            last,
            (3, Skipped, "else {}"),
        ],
        &[(at(4, 5), "Expected a statement, found a reserved word.")],
    );
}

/// Asserts that `condition` gives `nodes` and one problem, and that the block after it is read.
fn assert_condition(
    condition: &str,
    nodes: &[(usize, NodeKind, &str)],
    position: Position,
    reason: &str,
) {
    let statement = format!("if {condition} {{\n        return\n    }}");
    assert_body(
        &format!("{{\n    {statement}\n}}"),
        &[
            &[(3, If, statement.as_str())],
            nodes,
            &[
                (4, Block, "{\n        return\n    }"),
                (5, Return, "return"),
            ],
        ]
        .concat(),
        &[(position, reason)],
    );
}

#[test]
fn an_unread_condition_ends_before_its_block() {
    for condition in [
        "(a)",
        "(a",
        "a.b(c => { return d })",
        "a.match(b)",
        "[a, b].c(a)",
        "match a { 1 => { b }, else => c }",
        "match match a { 1 => 2 } { 2 => b }",
        "match a(match b { 1 => 2 }) { 2 => b }",
        "match a\n    { 1 => b }",
    ] {
        assert_condition(
            condition,
            &[(4, Unread, condition)],
            at(3, 8),
            EXPRESSION_NOT_READ,
        );
    }
    for (rest, position, reason) in [
        (" && b", at(3, 10), EXPRESSION_NOT_READ),
        (" &&\n        b", at(3, 10), EXPRESSION_NOT_READ),
        (":\n        b", at(3, 9), "Expected `{`, found `:`."),
        (" && match b { 1 => c }", at(3, 10), EXPRESSION_NOT_READ),
        (" and b", at(3, 10), "Expected `{`, found a name."),
        ("\n        .b()", at(4, 9), EXPRESSION_NOT_READ),
        (
            "\n        && b\n        && c",
            at(3, 9),
            "Expected `{`, found the end of the line.",
        ),
    ] {
        let condition = format!("a{rest}");
        let nodes = [(4, Unread, condition.as_str()), (5, Name, "a")];
        assert_condition(&condition, &nodes, position, reason);
    }
    for (condition, nodes, position, reason) in [
        (
            "g(a",
            &[(4, Incomplete, "g(a"), (5, Unread, "a"), (6, Name, "a")][..],
            at(3, 12),
            "Expected `,` or `)`, found `{`.",
        ),
        (
            "a == -b",
            &[
                (4, Incomplete, "a == -b"),
                (5, Name, "a"),
                (5, Unread, "-b"),
            ],
            at(3, 13),
            EXPRESSION_NOT_READ,
        ),
        (
            "g(\n        -b\n    ) == 2",
            &[
                (4, Incomplete, "g(\n        -b\n    ) == 2"),
                (5, Unread, "-b\n    ) == 2"),
            ],
            at(4, 9),
            EXPRESSION_NOT_READ,
        ),
        (
            "; b",
            &[(4, Skipped, "; b")],
            at(3, 8),
            "Expected a value, found `;`.",
        ),
    ] {
        assert_condition(condition, nodes, position, reason);
    }
}

#[test]
fn a_block_that_never_ends_ends_with_the_body() {
    let missing = (
        at(2, 1),
        "Expected `}` to close the body, found the end of the file.",
    );
    let inner = "if b {\n        return";
    let outer = format!("if a {{}} else {{\n        {inner}");
    let block = format!("{{\n        {inner}");
    let body = format!("{{\n    {outer}");
    let nodes = [
        (3, If, outer.as_str()),
        (4, Name, "a"),
        (4, Block, "{}"),
        (4, Else, &block),
        (5, If, inner),
        (6, Name, "b"),
        (6, Block, "{\n        return"),
        (7, Return, "return"),
    ];
    assert_body(&body, &nodes, &[missing]);
    assert_cut_off(
        &format!("function f()\n{body}\n"),
        &[
            &[(2, Parameters, "()"), (2, Body, body.as_str())],
            &nodes[..],
        ]
        .concat(),
        &[(
            at(2, 1),
            "Expected `}` to close the body, found a declaration line.",
        )],
        None,
    );
    // The string may hold each `}`.
    assert_body(
        "{ if a { return \"b } }",
        &[
            (3, If, "if a { return \"b } }"),
            (4, Name, "a"),
            (4, Block, "{ return \"b } }"),
            (5, Return, "return \"b } }"),
            (6, Incomplete, "\"b } }"),
        ],
        &[(
            at(2, 17),
            "Expected the string's closing quote, found the end of the line.",
        )],
    );
}

#[test]
fn a_block_may_open_below_its_if() {
    for gap in ["\n    ", " // why\n\n    // more\n    "] {
        let statement = format!("if a{gap}{{}}");
        assert_body(
            &format!("{{\n    {statement}\n}}"),
            &[(3, If, &statement), (4, Name, "a"), (4, Block, "{}")],
            &[],
        );
    }
    assert_body(
        "{\n    if\n    {}\n}",
        &[(3, If, "if\n    {}"), (4, Block, "{}")],
        &[(at(3, 7), "Expected a value, found the end of the line.")],
    );
    // Any other text below the condition is the next statement.
    assert_body(
        "{\n    if a\n\n        return\n}",
        &[(3, If, "if a"), (4, Name, "a"), (3, Return, "return")],
        &[(at(3, 9), "Expected `{`, found the end of the line.")],
    );
    assert_body(
        "{\n    if a\n    else {}\n}",
        &[(3, If, "if a"), (4, Name, "a"), (3, Skipped, "else {}")],
        &[
            (at(3, 9), "Expected `{`, found the end of the line."),
            (at(4, 5), "Expected a statement, found a reserved word."),
        ],
    );
    assert_body(
        "{ if a }",
        &[(3, If, "if a"), (4, Name, "a")],
        &[(at(2, 8), "Expected `{`, found `}`.")],
    );
}

#[test]
fn an_else_and_its_block_may_start_below_the_brace_before_them() {
    for gap in ["\n    ", " // why\n\n    // more\n    "] {
        let statement = format!("if a {{}}{gap}else if b{gap}{{}}{gap}else{gap}{{}}");
        assert_body(
            &format!("{{\n    {statement}\n}}"),
            &[
                (3, If, &statement),
                (4, Name, "a"),
                (4, Block, "{}"),
                (4, Name, "b"),
                (4, Block, "{}"),
                (4, Else, "{}"),
            ],
            &[],
        );
    }
    // An `if` on the line under an `else` is a statement of its own.
    assert_body(
        "{\n    if a {} else\n    if b {}\n}",
        &[
            (3, If, "if a {} else"),
            (4, Name, "a"),
            (4, Block, "{}"),
            (3, If, "if b {}"),
            (4, Name, "b"),
            (4, Block, "{}"),
        ],
        &[(at(3, 17), "Expected `{`, found the end of the line.")],
    );
}

#[test]
fn a_missing_brace_after_a_condition_with_its_own_problem_isnt_a_second_one() {
    for (statement, nodes, position, reason) in [
        (
            "if",
            &[][..],
            at(3, 7),
            "Expected a value, found the end of the line.",
        ),
        ("if !a", &[(4, Unread, "!a")], at(3, 8), EXPRESSION_NOT_READ),
        (
            "if a && b",
            &[(4, Unread, "a && b"), (5, Name, "a")],
            at(3, 10),
            EXPRESSION_NOT_READ,
        ),
        (
            "if \"a",
            &[(4, Incomplete, "\"a")],
            at(3, 8),
            "Expected the string's closing quote, found the end of the line.",
        ),
    ] {
        assert_body(
            &format!("{{\n    {statement}\n    return\n}}"),
            &[&[(3, If, statement)], nodes, &[(3, Return, "return")]].concat(),
            &[(position, reason)],
        );
    }
}

#[test]
fn text_that_isnt_read_goes_on_over_a_line_that_starts_with_a_brace() {
    for gap in ["\n    ", " // why\n\n    // more\n    "] {
        assert_one_unread(&format!("for a in b{gap}{{\n        return\n    }}"));
        assert_one_unread(&format!("elif a{gap}{{}}\n    else{gap}{{}}"));
        let skipped = format!("; x{gap}{{}}");
        assert_body(
            &format!("{{\n    {skipped}\n}}"),
            &[(3, Skipped, &skipped)],
            &[(at(3, 5), "Expected a statement, found `;`.")],
        );
    }
    assert_goes_on(
        "\n    {\n        return\n    }",
        at(4, 5),
        "Expected a statement, found `{`.",
    );
}

#[test]
fn a_reserved_word_is_a_locals_name_only_in_its_block() {
    /// The kinds of the values that are returned.
    fn returned(body: &str) -> Vec<NodeKind> {
        let (nodes, _) = outline(&format!("function f(try: Int)\n{{\n{body}}}\n"));
        let values = nodes.windows(2).filter(|pair| pair[0].1 == Return);
        values.map(|pair| pair[1].1).collect()
    }
    let block = "let match = 1\nreturn match\nreturn try";
    for body in [
        format!("if a {{\n{block}\n}}\n"),
        format!("if a {{}} else {{\n{block}\n}}\n"),
        format!("if a {{}} else if b {{\n{block}\n}}\n"),
    ] {
        assert_eq!(
            returned(&format!("{body}return match\nreturn try\n")),
            [Incomplete, Incomplete, Unread, Incomplete],
            "{body}"
        );
        assert_eq!(
            returned(&format!("let match = 1\n{body}return match\n")),
            [Incomplete, Incomplete, Incomplete],
            "{body}"
        );
    }
    // The word is what it was in the next condition too.
    assert_eq!(
        returned("if a {\nlet match = 1\n} else if match b { 1 => c } {\nreturn match\n}\n"),
        [Unread]
    );
}

#[test]
fn any_closing_bracket_closes_the_last_open_one() {
    assert_body(
        "{\n    var x = g(a]\n    b)\n    return \"ok\"\n}",
        &[
            (3, Unread, "var x = g(a]"),
            (3, Unread, "b)"),
            (3, Return, "return \"ok\""),
            (4, NodeKind::String, "\"ok\""),
        ],
        &[(at(3, 5), NOT_READ), (at(4, 5), NOT_READ)],
    );
}

#[test]
fn parsing_goes_on_after_an_unread_form() {
    assert_function(
        "function f(a: Int) -> List[Int]\nuses A\n{\n    var x = 1\n    return \"a\"\n}\n",
        &[
            (2, Parameters, "(a: Int)"),
            (3, Parameter, "a: Int"),
            (2, ReturnType, "-> List[Int]"),
            (3, Unread, "[Int]"),
            (2, Unread, "uses A"),
            (2, Body, "{\n    var x = 1\n    return \"a\"\n}"),
            (3, Unread, "var x = 1"),
            (3, Return, "return \"a\""),
            (4, NodeKind::String, "\"a\""),
        ],
        &[
            (at(1, 27), "`fam` doesn't read this return type yet."),
            (at(2, 1), "`fam` doesn't read header lines yet."),
            (at(4, 5), NOT_READ),
        ],
    );
}

#[test]
fn a_function_needs_a_name_on_its_line() {
    assert_function(
        "function (\nx y\n",
        &[(2, Skipped, "(\nx y")],
        &[(at(1, 10), "Expected the function's name, found `(`.")],
    );
    assert_function(
        "function (\n{\n}\n",
        &[(2, Skipped, "(\n{\n}")],
        &[(at(1, 10), "Expected the function's name, found `(`.")],
    );
    assert_function(
        "function\nhello()\n",
        &[(2, Skipped, "hello()")],
        &[(
            at(1, 9),
            "Expected the function's name, found the end of the line.",
        )],
    );
}

#[test]
fn a_reserved_word_is_a_name_only_with_what_follows_one() {
    for (first_lines, skipped, column, found) in [
        ("function in f()", &[(2, Skipped, "f()")][..], 13, "a name"),
        ("function in", &[], 12, "the end of the line"),
        ("function match {}", &[(2, Skipped, "{}")], 16, "`{`"),
        (
            "function match\n()",
            &[(2, Skipped, "()")],
            15,
            "the end of the line",
        ),
        (
            "function match // c\n()",
            &[(2, Skipped, "()")],
            16,
            "a comment",
        ),
    ] {
        assert_function(
            &format!("{first_lines}\n{{}}\n"),
            &[skipped, &[(2, Body, "{}")]].concat(),
            &[(at(1, column), &format!("Expected `(`, found {found}."))],
        );
    }
    assert_function(
        "function match",
        &[],
        &[(at(1, 15), "Expected `(`, found the end of the file.")],
    );
}

#[test]
fn the_first_line_after_a_reserved_word_is_read() {
    let problems = assert_nodes(
        "function match() -> String\n{}\n",
        &[
            (1, Function, "function match() -> String\n{}"),
            (2, Parameters, "()"),
            (2, ReturnType, "-> String"),
            (2, Body, "{}"),
        ],
    );
    assert_eq!(found(&problems), [(Code::ReservedWord, at(1, 10))]);
}

#[test]
fn a_function_needs_its_parentheses() {
    assert_function(
        "function hello -> String\n",
        &[(2, Skipped, "-> String")],
        &[(at(1, 16), "Expected `(`, found `->`.")],
    );
    assert_function(
        "function hello( -> String\n",
        &[(2, Parameters, "("), (2, Skipped, "-> String")],
        &[(at(1, 17), "Expected a parameter's name or `)`, found `->`.")],
    );
    assert_function(
        "function hello(; ) -> String\n",
        &[(2, Parameters, "("), (2, Skipped, "; ) -> String")],
        &[(at(1, 16), "Expected a parameter's name or `)`, found `;`.")],
    );
    assert_function(
        "function hello(a: Int -> String\n",
        &[
            (2, Parameters, "(a: Int"),
            (3, Parameter, "a: Int"),
            (2, Skipped, "-> String"),
        ],
        &[(at(1, 23), "Expected `,` or `)`, found `->`.")],
    );
    assert_function(
        "function hello(a: Int {\n",
        &[
            (2, Parameters, "(a: Int"),
            (3, Parameter, "a: Int"),
            (2, Skipped, "{"),
        ],
        &[(at(1, 23), "Expected `,` or `)`, found `{`.")],
    );
    assert_function(
        "function hello(a: Int\n",
        &[(2, Parameters, "(a: Int"), (3, Parameter, "a: Int")],
        &[(at(2, 1), "Expected `,` or `)`, found the end of the file.")],
    );
}

#[test]
fn an_arrow_needs_a_type_name() {
    assert_function(
        "function hello() ->\n",
        &[(2, Parameters, "()"), (2, ReturnType, "->")],
        &[(
            at(1, 20),
            "Expected a type name after `->`, found the end of the line.",
        )],
    );
    assert_function(
        "function hello() -> \"a\" b\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "->"),
            (2, Skipped, "\"a\" b"),
        ],
        &[(
            at(1, 21),
            "Expected a type name after `->`, found a string.",
        )],
    );
    assert_function(
        "function f() -> match\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "->"),
            (2, Skipped, "match"),
        ],
        &[(
            at(1, 17),
            "Expected a type name after `->`, found a reserved word.",
        )],
    );
}

#[test]
fn a_function_needs_a_body() {
    let parts = [(2, Parameters, "()"), (2, ReturnType, "-> String")];
    assert_function(
        "function f() -> String\n\nsay x\n",
        &[&parts[..], &[(2, Skipped, "say x")]].concat(),
        &[(at(3, 1), "Expected `{`, found a name.")],
    );
    assert_function(
        "function f()\n-> String\n",
        &[(2, Parameters, "()"), (2, Skipped, "-> String")],
        &[(at(2, 1), "Expected `{`, found `->`.")],
    );
    assert_function(
        "function f()",
        &[(2, Parameters, "()")],
        &[(at(1, 13), "Expected `{`, found the end of the file.")],
    );
    assert_function(
        "function f() -> Int\n=> 1\n",
        &[
            (2, Parameters, "()"),
            (2, ReturnType, "-> Int"),
            (2, Skipped, "=> 1"),
        ],
        &[(at(2, 1), "Expected `{`, found `=>`.")],
    );
}

#[test]
fn a_found_token_is_named_by_its_kind() {
    for (found, name) in [
        ("\"a\"", "a string"),
        ("\"a", "an unclosed string"),
        ("(", "`(`"),
        (")", "`)`"),
        ("{", "`{`"),
        ("}", "`}`"),
        ("->", "`->`"),
        (":", "`:`"),
        (",", "`,`"),
        (";", "`;`"),
        ("'a'", "a single-quoted string"),
        ("/* a */", "a block comment"),
        ("===", "`===`"),
        ("=", "`=`"),
        ("=>", "`=>`"),
        ("<", "a comparison operator"),
        ("1", "a number"),
        ("$", "an unknown character"),
    ] {
        assert_function(
            &format!("function {found}\n"),
            &[(2, Skipped, found)],
            &[(
                at(1, 10),
                &format!("Expected the function's name, found {name}."),
            )],
        );
    }
    for (found, name) in [("a", "a name"), ("let", "a reserved word")] {
        assert_function(
            &format!("function f {found}\n"),
            &[(2, Skipped, found)],
            &[(at(1, 12), &format!("Expected `(`, found {name}."))],
        );
    }
}

#[test]
fn a_comment_where_something_was_expected_is_the_token_found() {
    assert_function(
        "function // why\n",
        &[],
        &[(at(1, 10), "Expected the function's name, found a comment.")],
    );
    assert_function(
        "function // why\n    hello()\n",
        &[(2, Skipped, "hello()")],
        &[(at(1, 10), "Expected the function's name, found a comment.")],
    );
}

#[test]
fn a_problem_at_a_line_end_sits_after_its_last_character() {
    for line_break in ["\n", "\r\n"] {
        assert_function(
            &format!("function hello{line_break}"),
            &[],
            &[(at(1, 15), "Expected `(`, found the end of the line.")],
        );
    }
}

#[test]
fn a_problem_at_the_file_end_sits_there() {
    for (end, position) in [
        ("", at(1, 23)),
        ("\n", at(2, 1)),
        ("\r\n", at(2, 1)),
        ("\n// é", at(2, 6)),
    ] {
        assert_parses(
            &format!("function f() -> String{end}"),
            &[
                (1, Function, "function f() -> String"),
                (2, Parameters, "()"),
                (2, ReturnType, "-> String"),
            ],
            &[(position, "Expected `{`, found the end of the file.")],
        );
    }
}

#[test]
fn a_body_with_no_closing_brace_is_a_problem_at_its_opening_one() {
    let reason = "Expected `}` to close the body, found the end of the file.";
    assert_function(
        "function f() {",
        &[(2, Parameters, "()"), (2, Body, "{")],
        &[(at(1, 14), reason)],
    );
    assert_function(
        "function f() {\n    return\n",
        &[
            (2, Parameters, "()"),
            (2, Body, "{\n    return"),
            (3, Return, "return"),
        ],
        &[(at(1, 14), reason)],
    );
    assert_parses(
        "function f() {\n    return \"a\" // note\n\n// below\n",
        &[
            (1, Function, "function f() {\n    return \"a\" // note"),
            (2, Parameters, "()"),
            (2, Body, "{\n    return \"a\""),
            (3, Return, "return \"a\""),
            (4, NodeKind::String, "\"a\""),
        ],
        &[(at(1, 14), reason)],
    );
}

#[test]
fn an_unread_statement_doesnt_hide_a_missing_closing_brace() {
    let block = "while ok {\n        return \"a";
    assert_body(
        &format!("{{\n    {block}"),
        &[(3, Unread, block)],
        &[
            (
                at(2, 1),
                "Expected `}` to close the body, found the end of the file.",
            ),
            (at(3, 5), NOT_READ),
        ],
    );
    assert_body(
        "{\n    return\n    let _ = \"a }",
        &[(3, Return, "return"), (3, Unread, "let _ = \"a }")],
        &[
            (
                at(2, 1),
                "Expected `}` to close the body, found the end of the file.",
            ),
            (at(4, 5), "`fam` doesn't read `let _` yet."),
        ],
    );
    assert_body(
        "{ if a { let _ = \"b }",
        &[
            (3, If, "if a { let _ = \"b }"),
            (4, Name, "a"),
            (4, Block, "{ let _ = \"b }"),
            (5, Unread, "let _ = \"b }"),
        ],
        &[
            (
                at(2, 1),
                "Expected `}` to close the body, found the end of the file.",
            ),
            (at(2, 10), "`fam` doesn't read `let _` yet."),
        ],
    );
    assert_body(
        "{\n    return -1",
        &[(3, Return, "return -1"), (4, Unread, "-1")],
        &[
            (
                at(2, 1),
                "Expected `}` to close the body, found the end of the file.",
            ),
            (at(3, 12), EXPRESSION_NOT_READ),
        ],
    );
}

#[test]
fn an_unclosed_string_may_hold_the_closing_brace() {
    assert_body(
        "{ return \"a }",
        &[(3, Return, "return \"a }"), (4, Incomplete, "\"a }")],
        &[(
            at(2, 10),
            "Expected the string's closing quote, found the end of the line.",
        )],
    );
    assert_body(
        "{ return -\"a }",
        &[(3, Return, "return -\"a }"), (4, Unread, "-\"a }")],
        &[(at(2, 10), EXPRESSION_NOT_READ)],
    );
    assert_body(
        "{\n    var x = 1\n    return \"a }",
        &[
            (3, Unread, "var x = 1"),
            (3, Return, "return \"a }"),
            (4, Incomplete, "\"a }"),
        ],
        &[
            (at(3, 5), NOT_READ),
            (
                at(4, 12),
                "Expected the string's closing quote, found the end of the line.",
            ),
        ],
    );
}

#[test]
fn an_unclosed_string_in_a_value_may_hold_the_closing_brace() {
    for (kind, start) in [(Let, "let a ="), (Reassignment, "a =")] {
        let statement = format!("{start} \"x }}");
        assert_body(
            &format!("{{ {statement}"),
            &[(3, kind, &statement), (4, Incomplete, "\"x }")],
            &[(
                at(2, 4 + start.len()),
                "Expected the string's closing quote, found the end of the line.",
            )],
        );
    }
}

#[test]
fn an_earlier_unclosed_string_doesnt_hide_a_missing_closing_brace() {
    assert_body(
        "{\n    return \"a\n    return \"b\"",
        &[
            (3, Return, "return \"a"),
            (4, Incomplete, "\"a"),
            (3, Return, "return \"b\""),
            (4, NodeKind::String, "\"b\""),
        ],
        &[
            (
                at(2, 1),
                "Expected `}` to close the body, found the end of the file.",
            ),
            (
                at(3, 12),
                "Expected the string's closing quote, found the end of the line.",
            ),
        ],
    );
}

#[test]
fn a_function_ends_with_the_line_of_its_closing_brace() {
    assert_parses(
        "function a()\n{\n} // end\nfunction b()\n{\n}\n",
        &[
            (1, Function, "function a()\n{\n} // end"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
            (1, Function, "function b()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
        ],
        &[],
    );
}

#[test]
fn a_token_after_the_closing_brace_is_a_problem() {
    for (after, name) in [
        ("x y", "a name"),
        ("}", "`}`"),
        ("/* a */", "a block comment"),
    ] {
        assert_parses(
            &format!("function a()\n{{\n}} {after} // end\n// Says b.\nfunction b() {{}}\n"),
            &[
                (1, Function, &format!("function a()\n{{\n}} {after} // end")),
                (2, Parameters, "()"),
                (2, Body, "{\n}"),
                (2, Skipped, after),
                (1, Function, "// Says b.\nfunction b() {}"),
                (2, Parameters, "()"),
                (2, Body, "{}"),
            ],
            &[(
                at(3, 3),
                &format!("Expected the end of the line, found {name}."),
            )],
        );
    }
}

#[test]
fn a_line_after_a_function_is_back_at_the_top_level() {
    let problems = assert_nodes(
        "function f()\n{\n}\nsay hello\n",
        &[
            (1, Function, "function f()\n{\n}"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
            (1, Skipped, "say hello"),
        ],
    );
    assert_eq!(found(&problems), [(NotADeclaration, at(4, 1))]);
    let problems = assert_nodes(
        "say a\nfunction f() {}\nsay b\n",
        &[
            (1, Skipped, "say a"),
            (1, Function, "function f() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
            (1, Skipped, "say b"),
        ],
    );
    assert_eq!(
        found(&problems),
        [(NotADeclaration, at(1, 1)), (NotADeclaration, at(3, 1))]
    );
}

#[test]
fn a_keyword_alone_after_a_function_starts_a_declaration() {
    assert_parses(
        "function f() {}\ntype\n",
        &[
            (1, Function, "function f() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
            (1, Unread, "type"),
        ],
        &[(at(2, 1), "`fam` doesn't read `type` declarations yet.")],
    );
    assert_parses(
        "function f() {}\nfunction (\n",
        &[
            (1, Function, "function f() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
            (1, Function, "function ("),
            (2, Skipped, "("),
        ],
        &[(at(2, 10), "Expected the function's name, found `(`.")],
    );
}

#[test]
fn other_declaration_kinds_are_unread() {
    for keyword in [
        "type", "data", "enum", "const", "external", "provide", "api",
    ] {
        let reason = format!("`fam` doesn't read `{keyword}` declarations yet.");
        for (prefix, rest) in [("", ""), ("", " x"), ("private ", " x {\n}")] {
            let text = format!("{prefix}{keyword}{rest}");
            assert_parses(
                &format!("{text}\n"),
                &[(1, Unread, &text)],
                &[(at(1, prefix.len() + 1), &reason)],
            );
        }
    }
    // Neither starts a declaration alone.
    for word in ["main", "mcp"] {
        let text = format!("{word} x");
        let reason = format!("`fam` doesn't read `{word}` declarations yet.");
        assert_parses(
            &format!("{text}\n"),
            &[(1, Unread, &text)],
            &[(at(1, 1), &reason)],
        );
    }
}

#[test]
fn a_test_holds_its_lines() {
    let lines =
        "{\n    let b = 1\n    expect b == 1\n    expect b\n    expect GET \"/a\" answers 404\n}";
    let text = format!("test \"a\" {lines}");
    assert_parses(
        &format!("{text}\n"),
        &[
            (1, Test, &text),
            (2, Body, lines),
            (3, Let, "let b = 1"),
            (4, Int, "1"),
            (3, Expect, "expect b == 1"),
            (4, Comparison, "b == 1"),
            (5, Name, "b"),
            (5, Int, "1"),
            (3, Expect, "expect b"),
            (4, Name, "b"),
            (3, Expect, "expect GET \"/a\" answers 404"),
            (4, Unread, "GET \"/a\" answers 404"),
        ],
        &[(at(5, 12), "`fam` doesn't read route tests yet.")],
    );
}

#[test]
fn a_test_that_breaks_off_is_one_problem() {
    for (text, position, reason) in [
        (
            "test",
            at(1, 5),
            "Expected the test's name in double quotes, found the end of the file.",
        ),
        (
            "test\n",
            at(1, 5),
            "Expected the test's name in double quotes, found the end of the line.",
        ),
        (
            "test \"\\d {\n",
            at(1, 6),
            "Expected the test's name in double quotes, found an unclosed string.",
        ),
        // Neither `{` below is the body's own.
        (
            "test \"a\"\n    expect match b\n    {\n        1 => c\n    }\n    let d = b.map(e => {\n        return e\n    })\n    expect d\n}\n",
            at(2, 5),
            "Expected `{`, found a name.",
        ),
        (
            "test \"a\" {\n",
            at(1, 10),
            "Expected `}` to close the body, found the end of the file.",
        ),
        (
            "test \"a\" {\n    expect\n}\n",
            at(2, 11),
            "Expected a value, found the end of the line.",
        ),
    ] {
        assert_problems(text, &outline(text).1, &[(position, reason)]);
    }
}

#[test]
fn a_tests_name_has_two_escapes() {
    for (name, columns) in [
        (r#""reads C:\new""#, &[15][..]),
        (r#""says \"hi\"""#, &[]),
        (r#""reads C:\\new""#, &[]),
        (r#""matches \d+ and {name}""#, &[15]),
        (r#""writes \{name\}""#, &[14, 20]),
        (r#""caf\u{e9} opens""#, &[10]),
        (r#""C:\users\docs""#, &[9, 15]),
        // The column counts bytes, and so does the offset in the name.
        (r#""é \n""#, &[10]),
        (r#""ends \\""#, &[]),
    ] {
        let test = format!("test {name} {{}}");
        let problems = assert_nodes(&test, &[(1, Test, &test), (2, Body, "{}")]);
        let expected: Vec<_> = columns
            .iter()
            .map(|&column| (UnknownEscape, at(1, column)))
            .collect();
        assert_eq!(found(&problems), expected, "{name}");
    }
}

#[test]
fn a_declaration_with_export_is_unread() {
    for (first_line, column) in [
        ("export function f() -> String", 1),
        ("export private function f() -> String", 1),
        ("private export function f() -> String", 9),
        ("export type A = Int", 1),
    ] {
        for block in ["{\n    return \"a\"\n}", "{\n}"] {
            let text = format!("{first_line}\n{block}");
            assert_parses(
                &format!("{text}\n"),
                &[(1, Unread, &text)],
                &[(at(1, column), "`fam` doesn't read `export` yet.")],
            );
        }
    }
}

#[test]
fn an_unread_declaration_runs_to_the_next_declaration_line() {
    assert_parses(
        "type A = Int\nfoo\ntype\nfunction (\n\n// Says b.\nfunction b() {}\n",
        &[
            (1, Unread, "type A = Int\nfoo\ntype\nfunction ("),
            (1, Function, "// Says b.\nfunction b() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
        ],
        &[(at(1, 1), "`fam` doesn't read `type` declarations yet.")],
    );
}

#[test]
fn crlf_tabs_and_a_byte_order_mark_parse_like_lf_spaces_and_nothing() {
    let shape = |text: &str| {
        let (nodes, problems) = outline(text);
        let kinds: Vec<_> = nodes
            .iter()
            .map(|&(depth, kind, _)| (depth, kind))
            .collect();
        let reasons: Vec<_> = problems
            .iter()
            .map(|problem| (problem.position(), problem.reason().to_owned()))
            .collect();
        (kinds, reasons)
    };
    let unread = "function f(a: Int?) -> String\n{\n    return \"a\"\n}\n";
    let broken = "function f() ->\n    String\n";
    for (text, problems) in [(FORMATTED, 0), (unread, 1), (broken, 1)] {
        let plain = shape(text);
        assert_eq!(plain.1.len(), problems, "{text:?}");
        assert_eq!(plain.0[0], (1, Function), "{text:?}");
        for variant in [
            text.replace('\n', "\r\n"),
            text.replace("    ", "\t"),
            format!("\u{feff}{text}"),
        ] {
            assert_eq!(shape(&variant), plain, "{variant:?}");
        }
    }
}

#[test]
fn a_body_reports_each_broken_line_and_goes_on() {
    assert_body(
        "{\n    ; x\n    ) y\n    return \"ok\"\n}",
        &[
            (3, Skipped, "; x"),
            (3, Skipped, ") y"),
            (3, Return, "return \"ok\""),
            (4, NodeKind::String, "\"ok\""),
        ],
        &[
            (at(3, 5), "Expected a statement, found `;`."),
            (at(4, 5), "Expected a statement, found `)`."),
        ],
    );
}

#[test]
fn a_broken_line_that_opens_a_block_is_skipped_with_it() {
    let block = "; {\n        return \"a\"\n    } x";
    assert_body(
        &format!("{{\n    {block}\n    return \"b\"\n}}"),
        &[
            (3, Skipped, block),
            (3, Return, "return \"b\""),
            (4, NodeKind::String, "\"b\""),
        ],
        &[(at(3, 5), "Expected a statement, found `;`.")],
    );
}

#[test]
fn a_broken_statement_is_skipped_to_its_end() {
    let skipped = ") g(\n        a\n    )";
    assert_body(
        &format!("{{\n    {skipped}\n    return \"ok\"\n}}"),
        &[
            (3, Skipped, skipped),
            (3, Return, "return \"ok\""),
            (4, NodeKind::String, "\"ok\""),
        ],
        &[(at(3, 5), "Expected a statement, found `)`.")],
    );
}

#[test]
fn a_skip_in_a_body_ends_where_unread_text_does() {
    for end in ["}", " }", "\n}", " // note\n}"] {
        assert_body(
            &format!("{{ ; x{end}"),
            &[(3, Skipped, "; x")],
            &[(at(2, 3), "Expected a statement, found `;`.")],
        );
        assert_body(
            &format!("{{ return \"a\"; x{end}"),
            &[
                (3, Return, "return \"a\"; x"),
                (4, Unread, "\"a\"; x"),
                (5, NodeKind::String, "\"a\""),
            ],
            &[(at(2, 13), "Expected the end of the line, found `;`.")],
        );
    }
}

#[test]
fn a_skip_in_a_body_leaves_the_bodys_closing_brace() {
    assert_function(
        "function f()\n{ ; } {\n",
        &[
            (2, Parameters, "()"),
            (2, Body, "{ ; }"),
            (3, Skipped, ";"),
            (2, Skipped, "{"),
        ],
        &[
            (at(2, 3), "Expected a statement, found `;`."),
            (at(2, 7), "Expected the end of the line, found `{`."),
        ],
    );
}

#[test]
fn a_skip_after_the_closing_brace_ends_with_its_line() {
    assert_parses(
        "function f()\n{\n} {\nfunction (\n}\n",
        &[
            (1, Function, "function f()\n{\n} {"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
            (2, Skipped, "{"),
            (1, Function, "function (\n}"),
            (2, Skipped, "(\n}"),
        ],
        &[
            (at(3, 3), "Expected the end of the line, found `{`."),
            (at(4, 10), "Expected the function's name, found `(`."),
        ],
    );
}

#[test]
fn an_else_under_the_text_after_the_closing_brace_is_at_the_top_level() {
    let problems = assert_nodes(
        "function f()\n{\n} x\nelse {\n}\n",
        &[
            (1, Function, "function f()\n{\n} x"),
            (2, Parameters, "()"),
            (2, Body, "{\n}"),
            (2, Skipped, "x"),
            (1, Skipped, "else {\n}"),
        ],
    );
    assert_eq!(
        found(&problems),
        [(Syntax, at(3, 3)), (NotADeclaration, at(4, 1))]
    );
}

#[test]
fn a_skip_compares_tokens() {
    for skipped in [
        "; \"{\"",
        "; '{'",
        "; /* {\nfunction g() {}\n*/",
        "; {\n    \"}\" // }\n    }",
    ] {
        assert_body(
            &format!("{{\n    {skipped}\n    return\n}}"),
            &[(3, Skipped, skipped), (3, Return, "return")],
            &[(at(3, 5), "Expected a statement, found `;`.")],
        );
    }
    let skipped = "-> \"{\" '{' /* {\nfunction g() {}\n*/";
    assert_function(
        &format!("function f( {skipped} // {{\n{{\n}}\n"),
        &[
            (2, Parameters, "("),
            (2, Skipped, skipped),
            (2, Body, "{\n}"),
        ],
        &[(at(1, 13), "Expected a parameter's name or `)`, found `->`.")],
    );
}

#[test]
fn a_problem_in_the_first_lines_recovers_into_the_body() {
    let parameters = (2, Parameters, "()");
    for (first_line, parts, position, reason) in [
        (
            "function ( -> String",
            &[(2, Skipped, "( -> String")][..],
            at(1, 10),
            "Expected the function's name, found `(`.",
        ),
        (
            "function f -> String",
            &[(2, Skipped, "-> String")],
            at(1, 12),
            "Expected `(`, found `->`.",
        ),
        (
            "function f( -> String",
            &[(2, Parameters, "("), (2, Skipped, "-> String")],
            at(1, 13),
            "Expected a parameter's name or `)`, found `->`.",
        ),
        (
            "function f() -> ; x",
            &[parameters, (2, ReturnType, "->"), (2, Skipped, "; x")],
            at(1, 17),
            "Expected a type name after `->`, found `;`.",
        ),
        (
            "function f() ; x",
            &[parameters, (2, Skipped, "; x")],
            at(1, 14),
            "Expected `->` and a type, or `{`, found `;`.",
        ),
        // A parameter named `match` brings no arms.
        (
            "function f(a Int, match: Int) -> Int",
            &[
                (2, Parameters, "(a"),
                (3, Parameter, "a"),
                (2, Skipped, "Int, match: Int) -> Int"),
            ],
            at(1, 14),
            "Expected `:` and the parameter's type, found a name.",
        ),
        // The `{` of a type doesn't open the body, and one after a type does.
        (
            "function f(): { a: Int }",
            &[parameters, (2, Skipped, ": { a: Int }")],
            at(1, 13),
            "Expected `->` and a type, or `{`, found `:`.",
        ),
        (
            "function f() : A?",
            &[parameters, (2, Skipped, ": A?")],
            at(1, 14),
            "Expected `->` and a type, or `{`, found `:`.",
        ),
        (
            "function f() : A<B, C>",
            &[parameters, (2, Skipped, ": A<B, C>")],
            at(1, 14),
            "Expected `->` and a type, or `{`, found `:`.",
        ),
        (
            "function f() : A<>",
            &[parameters, (2, Skipped, ": A<>")],
            at(1, 14),
            "Expected `->` and a type, or `{`, found `:`.",
        ),
    ] {
        let body = [
            (2, Body, "{\n    return \"a\"\n}"),
            (3, Return, "return \"a\""),
            (4, NodeKind::String, "\"a\""),
        ];
        for before_body in [" ", "\n", " // note\n\n// why\n"] {
            assert_function(
                &format!("{first_line}{before_body}{}\n", body[0].2),
                &[parts, &body].concat(),
                &[(position, reason)],
            );
        }
    }
}

#[test]
fn a_first_line_that_breaks_off_recovers_into_the_body() {
    for (first_line, found) in [
        ("function f", "the end of the line"),
        ("function f// why", "a comment"),
    ] {
        assert_function(
            &format!("{first_line}\n{{\n}}\n"),
            &[(2, Body, "{\n}")],
            &[(at(1, 11), &format!("Expected `(`, found {found}."))],
        );
    }
}

#[test]
fn a_brace_found_in_the_first_lines_is_skipped_with_its_block() {
    let skipped = "{\n    if ok {\n    }\n    return \"a\"\n}\nsay x";
    assert_function(
        &format!("function f(a: Int {skipped}\n{{\n}}\n"),
        &[
            (2, Parameters, "(a: Int"),
            (3, Parameter, "a: Int"),
            (2, Skipped, skipped),
            (2, Body, "{\n}"),
        ],
        &[(at(1, 19), "Expected `,` or `)`, found `{`.")],
    );
}

#[test]
fn a_closing_brace_in_the_first_lines_is_skipped_like_any_token() {
    assert_function(
        "function f(} -> String } {}\n",
        &[
            (2, Parameters, "("),
            (2, Skipped, "} -> String }"),
            (2, Body, "{}"),
        ],
        &[(at(1, 12), "Expected a parameter's name or `)`, found `}`.")],
    );
}

#[test]
fn a_skip_doesnt_hide_a_missing_closing_brace() {
    let missing = "Expected `}` to close the body, found the end of the file.";
    for skipped in ["; x", "; \"x"] {
        assert_body(
            &format!("{{\n    {skipped}"),
            &[(3, Skipped, skipped)],
            &[
                (at(2, 1), missing),
                (at(3, 5), "Expected a statement, found `;`."),
            ],
        );
    }
    assert_body(
        "{\n    return \"a\n    ; x",
        &[
            (3, Return, "return \"a"),
            (4, Incomplete, "\"a"),
            (3, Skipped, "; x"),
        ],
        &[
            (at(2, 1), missing),
            (
                at(3, 12),
                "Expected the string's closing quote, found the end of the line.",
            ),
            (at(4, 5), "Expected a statement, found `;`."),
        ],
    );
}

/// Asserts that a declaration line, under the lines `function`, ends that function and starts its own declaration.
/// `parts` is every node below the function, and `problems` is the function's problems, as for `assert_parses`.
/// When `expected` names what was expected at the declaration line, one more problem there says so.
/// `main` stands for every kind that isn't read, since `fam` reads it last.
fn assert_cut_off(
    function: &str,
    parts: &[(usize, NodeKind, &str)],
    problems: &[(Position, &str)],
    expected: Option<&str>,
) {
    // The lines above the declaration, its own text, the column of its first word, and the form `fam` doesn't read, if any.
    for (above, declaration, column, unread) in [
        ("", "function g() {}", 1, None),
        ("", "private function g() {}", 1, None),
        ("", " \tfunction g() {}", 3, None),
        ("", "    private function g() {}", 5, None),
        ("", "// Says g.\n  // Twice.\n  function g() {}", 3, None),
        ("\n// Not its own.\n\n", "function g() {}", 1, None),
        (
            "// Not its own.\n\n",
            "// Its own.\nmain b",
            1,
            Some("`main` declarations"),
        ),
        ("", "main \"b\"", 1, Some("`main` declarations")),
        ("", "export function g() {}", 1, Some("`export`")),
        ("", "  export private main B", 3, Some("`export`")),
    ] {
        let text = format!("{function}{above}{declaration}\n");
        let position = at(text.lines().count(), column);
        let expected = expected.map(|what| format!("Expected {what}, found a declaration line."));
        let unread_reason = unread.map(|form| format!("`fam` doesn't read {form} yet."));
        let at_declaration: Vec<_> = [&expected, &unread_reason]
            .into_iter()
            .flatten()
            .map(|reason| (position, reason.as_str()))
            .collect();
        let declared = match unread {
            Some(_) => vec![(1, Unread, declaration)],
            None => vec![
                (1, Function, declaration),
                (2, Parameters, "()"),
                (2, Body, "{}"),
            ],
        };
        let cut_off = (1, Function, function.trim_end());
        assert_parses(
            &text,
            &[&[cut_off], parts, &declared].concat(),
            &[problems, &at_declaration].concat(),
        );
    }
}

#[test]
fn a_declaration_line_between_the_first_lines_starts_a_new_declaration() {
    let parameters = (2, Parameters, "()");
    assert_cut_off("function f()\n", &[parameters], &[], Some("`{`"));
    assert_cut_off(
        "function f() -> String\n",
        &[parameters, (2, ReturnType, "-> String")],
        &[],
        Some("`{`"),
    );
    assert_cut_off(
        "function f()\nuses A,\n    B\n",
        &[parameters, (2, Unread, "uses A,\n    B")],
        &[(at(2, 1), "`fam` doesn't read header lines yet.")],
        Some("`{`"),
    );
}

#[test]
fn a_declaration_line_under_a_first_line_that_breaks_off_starts_a_new_declaration() {
    for (first_line, parts, column, what) in [
        ("function", &[][..], 9, "the function's name"),
        ("function f", &[], 11, "`(`"),
        (
            "function f() ->",
            &[(2, Parameters, "()"), (2, ReturnType, "->")],
            16,
            "a type name after `->`",
        ),
    ] {
        let reason = format!("Expected {what}, found the end of the line.");
        assert_cut_off(
            &format!("{first_line}\n"),
            parts,
            &[(at(1, column), &reason)],
            None,
        );
    }
}

#[test]
fn a_declaration_line_inside_the_parentheses_starts_a_new_declaration() {
    assert_cut_off(
        "function f(\n",
        &[(2, Parameters, "(")],
        &[],
        Some("a parameter's name or `)`"),
    );
    assert_cut_off(
        "function f(\n    a: Int,\n",
        &[(2, Parameters, "(\n    a: Int,"), (3, Parameter, "a: Int")],
        &[],
        Some("a parameter's name"),
    );
}

#[test]
fn a_declaration_line_inside_skipped_first_lines_starts_a_new_declaration() {
    assert_cut_off(
        "function f( -> String\nsay x\n",
        &[(2, Parameters, "("), (2, Skipped, "-> String\nsay x")],
        &[(at(1, 13), "Expected a parameter's name or `)`, found `->`.")],
        None,
    );
    assert_cut_off(
        "function f( {\n    return \"a\"\n",
        &[(2, Parameters, "("), (2, Skipped, "{\n    return \"a\"")],
        &[(at(1, 13), "Expected a parameter's name or `)`, found `{`.")],
        None,
    );
}

#[test]
fn a_declaration_line_inside_a_body_starts_a_new_declaration() {
    let unclosed = (
        at(2, 1),
        "Expected `}` to close the body, found a declaration line.",
    );
    let broken = (at(3, 5), "Expected a statement, found `;`.");
    let unread = (at(3, 5), NOT_READ);
    for (statement, node, problems) in [
        ("return", Return, &[unclosed][..]),
        ("var x = 1", Unread, &[unclosed, unread]),
        ("; x", Skipped, &[unclosed, broken]),
        (
            "while ok {\n        while ok {",
            Unread,
            &[unclosed, unread],
        ),
        ("; {\n        return \"a\"", Skipped, &[unclosed, broken]),
    ] {
        let body = format!("{{\n    {statement}");
        assert_cut_off(
            &format!("function f()\n{body}\n"),
            &[
                (2, Parameters, "()"),
                (2, Body, &body),
                (3, node, statement),
            ],
            problems,
            None,
        );
    }
    assert_cut_off(
        "function f()\n{\n",
        &[(2, Parameters, "()"), (2, Body, "{")],
        &[unclosed],
        None,
    );
    assert_cut_off(
        "function f()\n{\n    return g(\n",
        &[
            (2, Parameters, "()"),
            (2, Body, "{\n    return g("),
            (3, Return, "return g("),
            (4, Incomplete, "g("),
        ],
        &[unclosed],
        Some("a value"),
    );
}

#[test]
fn every_declaration_keyword_ends_the_declaration_above_it() {
    for keyword in KEYWORDS {
        let line = format!("{keyword} x");
        let (nodes, _) = outline(&format!("function f()\n{{\n    return g(\n{line}\n"));
        let last = nodes.iter().rfind(|(depth, ..)| *depth == 1);
        assert_eq!(last.map(|(.., text)| text.as_str()), Some(&*line));
    }
}

#[test]
fn a_declaration_line_inside_an_open_bracket_starts_a_new_declaration() {
    assert_cut_off(
        "function f()\n{\n    var x = g(a,\n",
        &[
            (2, Parameters, "()"),
            (2, Body, "{\n    var x = g(a,"),
            (3, Unread, "var x = g(a,"),
        ],
        &[
            (
                at(2, 1),
                "Expected `}` to close the body, found a declaration line.",
            ),
            (at(3, 5), NOT_READ),
        ],
        None,
    );
}

#[test]
fn an_unclosed_string_above_a_declaration_line_may_hold_the_closing_brace() {
    assert_cut_off(
        "function f()\n{ return \"a }\n",
        &[
            (2, Parameters, "()"),
            (2, Body, "{ return \"a }"),
            (3, Return, "return \"a }"),
            (4, Incomplete, "\"a }"),
        ],
        &[(
            at(2, 10),
            "Expected the string's closing quote, found the end of the line.",
        )],
        None,
    );
}

#[test]
fn a_keyword_alone_inside_a_function_doesnt_start_a_declaration() {
    assert_function(
        "function f(\ntype: Int\n)\nuses A\nfunction (\n{\n    private test\n    return\n}\n",
        &[
            (2, Parameters, "(\ntype: Int\n)"),
            (3, Parameter, "type: Int"),
            (2, Unread, "uses A\nfunction ("),
            (2, Body, "{\n    private test\n    return\n}"),
            (3, Unread, "private test"),
            (3, Return, "return"),
        ],
        &[
            (at(4, 1), "`fam` doesn't read header lines yet."),
            (at(7, 5), NOT_READ),
        ],
    );
}

#[test]
fn declaration_words_inside_a_line_dont_start_a_declaration() {
    let parameters = (2, Parameters, "()");
    let nested = "function g() {}";
    for (text, parts, position, reason) in [
        (
            "function f() { function g() {} }\n",
            &[
                parameters,
                (2, Body, "{ function g() {} }"),
                (3, Unread, nested),
            ][..],
            at(1, 16),
            NOT_READ,
        ),
        (
            "function f() {\n  return x function g() {}\n}\n",
            &[
                parameters,
                (2, Body, "{\n  return x function g() {}\n}"),
                (3, Return, "return x function g() {}"),
                (4, Unread, "x function g() {}"),
                (5, Name, "x"),
            ],
            at(2, 12),
            "Expected the end of the line, found a name.",
        ),
        (
            "private function hello( function g()) {}\n",
            &[
                (2, Parameters, "( function"),
                (3, Parameter, "function"),
                (2, Skipped, "g())"),
                (2, Body, "{}"),
            ],
            at(1, 34),
            "Expected `:` and the parameter's type, found a name.",
        ),
        (
            "function f() {\n  /* a\n*/ function g() {}\n}\n",
            &[
                parameters,
                (2, Body, "{\n  /* a\n*/ function g() {}\n}"),
                (3, Skipped, "/* a\n*/ function g() {}"),
            ],
            at(2, 3),
            "Expected a statement, found a block comment.",
        ),
    ] {
        assert_function(text, parts, &[(position, reason)]);
    }
}

#[test]
fn a_function_cut_off_keeps_the_comment_on_its_last_line() {
    assert_parses(
        "function f() // note\n// Says g.\nfunction g() {}",
        &[
            (1, Function, "function f() // note"),
            (2, Parameters, "()"),
            (1, Function, "// Says g.\nfunction g() {}"),
            (2, Parameters, "()"),
            (2, Body, "{}"),
        ],
        &[(at(3, 1), "Expected `{`, found a declaration line.")],
    );
}

/// The blocks of `dev/design.md` that aren't Familiar code, each by its first line.
const NOT_CODE: [&str; 4] = [
    "HTTP/1.1 403 Forbidden",
    "LoadCredential=OddsApi.key:/etc/odds/api-key",
    "fam run: fetch-odds won't start",
    "FAM0031  unhandled failure                     people.fam:27",
];

/// The fenced blocks of `dev/design.md`, each as the line of its first fence and its text.
/// It panics on a fence that has lost its partner, rather than leave a block out or join it to the next.
fn design_blocks() -> Vec<(usize, String)> {
    let mut blocks = Vec::new();
    let mut open: Option<(usize, String)> = None;
    let mut above = "";
    for (number, line) in (1..).zip(include_str!("../../../dev/design.md").lines()) {
        if line == "```" {
            assert_eq!(
                above.is_empty(),
                open.is_none(),
                "an empty line stands above each first fence and above no last one: dev/design.md:{number} breaks that, or a fence above it is lost"
            );
            match open.take() {
                Some(block) => blocks.push(block),
                None => open = Some((number, String::new())),
            }
        } else {
            assert!(
                !line.contains("```") && !line.contains("~~~"),
                "a fence is \"```\" alone on its line, and dev/design.md:{number} is {line:?}"
            );
            if let Some((_, code)) = &mut open {
                code.push_str(line);
                code.push('\n');
            }
        }
        above = line;
    }
    let unclosed = open.map(|(fence, _)| fence);
    assert_eq!(unclosed, None, "the fence at this line is never closed");
    blocks
}

#[test]
fn no_sample_of_the_design_is_called_wrong() {
    let mut blocks = design_blocks();
    for name in NOT_CODE {
        let named = blocks.extract_if(.., |(_, code)| code.lines().next() == Some(name));
        assert_eq!(
            named.count(),
            1,
            "blocks that start with {name:?}, from `NOT_CODE`"
        );
    }
    let mut wrong = Vec::new();
    for (fence, mut code) in blocks {
        // No declaration starts with a reserved word, so such a block is a part of a function.
        let first_word = code.split_whitespace().next();
        if first_word.is_some_and(|word| RESERVED.contains(&word)) {
            code = format!("function f() {{ {code}}}");
        }
        // Each line of the code keeps its number in the design.
        let text = "\n".repeat(fence) + &code;
        let parse = parse("dev/design.md", &text);
        parse.tree.check(&text);
        for problem in parse.problems {
            let words = problem.words();
            if !words.starts_with("`fam` doesn't read ") {
                let place = problem.location();
                wrong.push(format!("{place}, in the block at line {fence}: {words}"));
            }
        }
    }
    assert!(
        wrong.is_empty(),
        "Make the parser read the form, or say that `fam` doesn't read it yet. Only the maintainer changes a sample. A new block that isn't Familiar code goes in `NOT_CODE`, and one that is a part of a function starts with a reserved word.\n{}",
        wrong.join("\n")
    );
}
