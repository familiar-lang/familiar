use std::ops::Range;

use strum::IntoEnumIterator;

use super::lexer::{TokenKind, lex};
use super::{
    Node, NodeId, NodeKind, Start, Step, Tree, Visit, declaration_start, parse, string_value,
};
use crate::tests::PATH;
use crate::tests::files::FORMATTED;

/// Texts that a lexer or a parser could get wrong.
pub(super) const INPUTS: [&str; 10] = [
    "",
    FORMATTED,
    "a\r\nb",
    "\tx",
    "\u{feff}// c",
    "\"open",
    "/* open",
    "'it\\'s",
    "\u{1b}é",
    "a\u{feff}b",
];

/// Written apart from `RESERVED_WORDS` in `src/syntax/lexer.rs`, so a changed list turns the tests red.
pub(super) const RESERVED: [&str; 16] = [
    "let",
    "var",
    "return",
    "fail",
    "if",
    "else",
    "for",
    "in",
    "break",
    "continue",
    "match",
    "try",
    "unreachable",
    "true",
    "false",
    "none",
];

/// The words that start a declaration line. Written apart from the lists in `src/syntax.rs`, so a changed list turns the tests red.
pub(super) const KEYWORDS: [&str; 11] = [
    "type", "data", "enum", "const", "external", "provide", "function", "api", "test", "main",
    "mcp",
];

/// A text that holds every kind of token, and `é`.
const SAMPLE: &str = "\u{feff}// Says hello.\r\nfunction hello(a: Int, b: Int) -> String\n{\n\treturn \"Hello, é\";\n}\n/* a\n*/ x === 'c' $ 1 _1 = => <\n\"open";

#[test]
fn the_sample_holds_every_kind_of_token() {
    let kinds: Vec<_> = lex(SAMPLE).iter().map(|token| token.kind).collect();
    for kind in TokenKind::iter() {
        assert!(kinds.contains(&kind), "the sample holds no {kind:?}");
    }
}

#[test]
fn declaration_start_reads_a_keyword_then_a_word_or_string() {
    for keyword in KEYWORDS {
        assert_eq!(
            declaration_start(&format!("{keyword} x")),
            Start::DeclarationLine,
            "{keyword:?}"
        );
    }
    for (line, start) in [
        ("function f()", Start::DeclarationLine),
        ("  private function f", Start::DeclarationLine),
        ("test \"a name\"", Start::DeclarationLine),
        ("function \"open", Start::DeclarationLine),
        ("export function f", Start::DeclarationLine),
        ("export private function f", Start::DeclarationLine),
        ("private export function f", Start::DeclarationLine),
        ("\t export\tfunction \tf", Start::DeclarationLine),
        ("function\"a\"", Start::DeclarationLine),
        ("function é", Start::DeclarationLine),
        ("function _f", Start::DeclarationLine),
        ("function match", Start::DeclarationLine),
        ("main \"a name\"", Start::DeclarationLine),
        ("private mcp x", Start::DeclarationLine),
        ("function (", Start::Keyword),
        ("type", Start::Keyword),
        ("function 'a'", Start::Keyword),
        ("export function (", Start::Keyword),
        ("function(x)", Start::Keyword),
        ("function 1", Start::Keyword),
        ("main()", Start::None),
        ("mcp", Start::None),
        ("/* x */ function f", Start::None),
        ("private x", Start::None),
        ("export x", Start::None),
        ("let x", Start::None),
        ("// function f", Start::None),
        ("functions f", Start::None),
        ("exportfunction f", Start::None),
        ("function1 f", Start::None),
        ("function_f", Start::None),
        ("functioné f", Start::None),
        ("export export function f", Start::None),
        ("private private function f", Start::None),
        ("export private export function f", Start::None),
        ("export private private function f", Start::None),
        ("\u{feff}function f", Start::None),
        ("\u{a0}function f", Start::None),
        ("function\u{a0}f", Start::Keyword),
        ("export\u{a0}function f", Start::None),
    ] {
        assert_eq!(declaration_start(line), start, "{line:?}");
    }
}

#[test]
fn parsing_any_prefix_never_fails_and_prints_back_exactly() {
    let prefixes = SAMPLE
        .char_indices()
        .map(|(end, _)| end)
        .chain([SAMPLE.len()])
        .map(|end| SAMPLE.get(..end).unwrap());
    for text in prefixes.chain(INPUTS) {
        let tree = parse(PATH, text).tree;
        tree.check(text);
        assert_eq!(tree.kind(tree.root()), NodeKind::File, "{text:?}");
    }
}

/// Each before its children, in the order of the text.
fn nodes(tree: &Tree) -> Vec<NodeId> {
    let mut nodes = Vec::new();
    let mut stack = vec![tree.root()];
    while let Some(id) = stack.pop() {
        nodes.push(id);
        stack.extend(tree.children(id).iter().rev());
    }
    nodes
}

#[test]
fn a_walk_gives_every_node_and_token_in_order() {
    for text in INPUTS.into_iter().chain([SAMPLE]) {
        let tree = parse(PATH, text).tree;
        let mut nodes = nodes(&tree).into_iter();
        let mut walked = String::new();
        // Each node that hasn't ended, with the length of the text before it.
        let mut open = Vec::new();
        for step in tree.walk() {
            match step {
                Step::Enter(kind) => {
                    let id = nodes.next().unwrap();
                    assert_eq!(kind, tree.kind(id), "{id:?} in {text:?}");
                    open.push((id, walked.len()));
                }
                Step::Token(_, token) => {
                    assert!(!open.is_empty(), "{token:?} is in no node of {text:?}");
                    walked.push_str(token);
                }
                Step::Leave => {
                    let (id, start) = open.pop().unwrap();
                    let node_text = walked.get(start..).unwrap();
                    assert_eq!(node_text, tree.text_of(id), "{id:?} in {text:?}");
                }
            }
        }
        assert_eq!(walked, text);
        assert_eq!(nodes.next(), None, "a node of {text:?} isn't in the walk");
        assert_eq!(open, [], "{text:?}");
    }

    let tree = parse(PATH, "function f() {}").tree;
    let steps: Vec<_> = tree.walk().collect();
    assert_eq!(
        steps,
        [
            Step::Enter(NodeKind::File),
            Step::Enter(NodeKind::Function),
            Step::Token(TokenKind::Name, "function"),
            Step::Token(TokenKind::Space, " "),
            Step::Token(TokenKind::Name, "f"),
            Step::Enter(NodeKind::Parameters),
            Step::Token(TokenKind::OpenParen, "("),
            Step::Token(TokenKind::CloseParen, ")"),
            Step::Leave,
            Step::Token(TokenKind::Space, " "),
            Step::Enter(NodeKind::Body),
            Step::Token(TokenKind::OpenBrace, "{"),
            Step::Token(TokenKind::CloseBrace, "}"),
            Step::Leave,
            Step::Leave,
            Step::Leave,
        ]
    );
}

#[test]
fn visits_give_each_node_as_it_starts_and_as_it_ends() {
    let tree = parse(PATH, "function f()\n{\n    return \"a\"\n    return\n}\n").tree;
    let function = tree.child(tree.root(), NodeKind::Function).unwrap();
    let body = tree.child(function, NodeKind::Body).unwrap();
    let visits: Vec<_> = tree
        .visits(body)
        .map(|visit| match visit {
            Visit::Enter(id) => ("enter", tree.kind(id)),
            Visit::Leave(id) => ("leave", tree.kind(id)),
        })
        .collect();
    assert_eq!(
        visits,
        [
            ("enter", NodeKind::Body),
            ("enter", NodeKind::Return),
            ("enter", NodeKind::String),
            ("leave", NodeKind::String),
            ("leave", NodeKind::Return),
            ("enter", NodeKind::Return),
            ("leave", NodeKind::Return),
            ("leave", NodeKind::Body),
        ]
    );
}

#[test]
fn a_parameters_name_is_its_first_word_unless_that_is_reserved() {
    let tree = parse(PATH, "function f(a: Int, in: Int, b)\n{}\n").tree;
    let names: Vec<_> = nodes(&tree)
        .into_iter()
        .filter(|&id| tree.kind(id) == NodeKind::Parameter)
        .map(|id| tree.declared_name(id).map(|token| token.text.as_str()))
        .collect();
    assert_eq!(names, [Some("a"), None, Some("b")]);
}

#[test]
fn a_test_has_a_name_unless_the_text_right_after_it_is_skipped() {
    for (text, name) in [
        ("test \"a\"\nuses b\n{}\n", Some("\"a\"")),
        ("test \"a\" {} \"b\"\n", Some("\"a\"")),
        ("test \"a\" \"b\" {}\n", None),
        ("const a = \"b\"\n", None),
    ] {
        let tree = parse(PATH, text).tree;
        let declaration = tree.children(tree.root())[0];
        let found = tree.test_name(declaration);
        assert_eq!(found.map(|token| token.text.as_str()), name, "{text:?}");
    }
}

#[test]
fn a_strings_value_is_what_it_says() {
    for (text, value) in [
        (r#""""#, Ok("")),
        (r#""reads {name}""#, Ok("reads {name}")),
        (r#""says \"hi\"""#, Ok(r#"says "hi""#)),
        (r#""reads C:\\new""#, Ok(r"reads C:\new")),
        (r#""ends \\""#, Ok(r"ends \")),
        (r#""é \n""#, Err(vec![4])),
        (r#""C:\users\docs""#, Err(vec![3, 9])),
    ] {
        assert_eq!(string_value(text), value.map(str::to_owned), "{text}");
    }
}

#[test]
fn a_brace_inside_a_body_doesnt_close_it() {
    for (text, closed) in [
        ("function f()\n{\n    if a {\n    }\n}\n", true),
        ("function f()\n{\n    if a {\n    }\n", false),
    ] {
        let tree = parse(PATH, text).tree;
        let function = tree.child(tree.root(), NodeKind::Function).unwrap();
        let body = tree.child(function, NodeKind::Body).unwrap();
        let brace = tree.closing(body, TokenKind::CloseBrace);
        assert_eq!(brace.is_some(), closed, "{text:?}");
    }
}

#[test]
fn a_comparison_has_the_operator_among_its_own_tokens_alone() {
    for (value, operator) in [
        ("a < b(a == 1)", Some("<")),
        ("a = b(a > 1)", None),
        ("a = 1\n    return a != 1", None),
    ] {
        let text = format!("function f()\n{{\n    return {value}\n}}\n");
        let tree = parse(PATH, &text).tree;
        let comparison = nodes(&tree)
            .into_iter()
            .find(|&id| tree.kind(id) == NodeKind::Comparison)
            .unwrap();
        let found = tree.operator(comparison).map(|token| token.text.as_str());
        assert_eq!(found, operator, "{value:?}");
    }
}

/// The first of `nodes` is its root.
fn hand_built(text: &str, nodes: Vec<Node>) -> Tree {
    Tree {
        tokens: lex(text),
        nodes,
    }
}

/// `children` are indexes into the tree's nodes.
fn node(kind: NodeKind, tokens: Range<usize>, children: &[usize]) -> Node {
    Node {
        kind,
        tokens,
        children: children.iter().copied().map(NodeId).collect(),
    }
}

#[test]
#[should_panic(expected = "isn't reached from the root")]
fn check_ranges_fails_on_a_node_the_root_doesnt_reach() {
    let nodes = vec![
        node(NodeKind::File, 0..3, &[]),
        node(NodeKind::Skipped, 0..3, &[]),
    ];
    hand_built("say hello", nodes).check_ranges();
}

#[test]
#[should_panic(expected = "is reached twice from the root")]
fn check_ranges_fails_on_a_node_that_is_its_own_child() {
    let nodes = vec![
        node(NodeKind::File, 0..3, &[1]),
        node(NodeKind::Skipped, 0..3, &[1]),
    ];
    hand_built("say hello", nodes).check_ranges();
}

#[test]
#[should_panic(expected = "isn't inside")]
fn check_ranges_fails_on_a_child_that_starts_before_its_parent() {
    let nodes = vec![
        node(NodeKind::File, 0..3, &[1]),
        node(NodeKind::Function, 1..3, &[2]),
        node(NodeKind::Skipped, 0..2, &[]),
    ];
    hand_built("say hello", nodes).check_ranges();
}

#[test]
#[should_panic(expected = "isn't inside")]
fn check_ranges_fails_on_a_child_that_ends_after_its_parent() {
    let nodes = vec![
        node(NodeKind::File, 0..3, &[1]),
        node(NodeKind::Function, 0..1, &[2]),
        node(NodeKind::Skipped, 0..2, &[]),
    ];
    hand_built("say hello", nodes).check_ranges();
}

#[test]
#[should_panic(expected = "isn't inside")]
fn check_ranges_fails_on_children_that_overlap() {
    let nodes = vec![
        node(NodeKind::File, 0..3, &[1, 2]),
        node(NodeKind::Skipped, 0..2, &[]),
        node(NodeKind::Skipped, 1..3, &[]),
    ];
    hand_built("say hello", nodes).check_ranges();
}

#[test]
#[should_panic(expected = "isn't inside")]
fn check_ranges_fails_on_a_child_that_ends_before_it_starts() {
    let backwards = Range { start: 2, end: 1 };
    let nodes = vec![
        node(NodeKind::File, 0..3, &[1]),
        node(NodeKind::Skipped, backwards, &[]),
    ];
    hand_built("say hello", nodes).check_ranges();
}

#[test]
#[should_panic(expected = "isn't inside")]
fn check_ranges_fails_on_a_child_that_holds_no_token() {
    let nodes = vec![
        node(NodeKind::File, 0..3, &[1]),
        node(NodeKind::Skipped, 1..1, &[]),
    ];
    hand_built("say hello", nodes).check_ranges();
}

#[test]
#[should_panic(expected = "doesn't start its own declaration")]
fn check_fails_on_a_declaration_line_inside_a_declaration() {
    let nodes = vec![
        node(NodeKind::File, 0..5, &[1]),
        node(NodeKind::Unread, 0..5, &[]),
    ];
    hand_built("type\ntype b", nodes).check("type\ntype b");
}

#[test]
#[should_panic(expected = "doesn't start its own declaration")]
fn check_fails_on_a_declaration_line_in_skipped_text() {
    let nodes = vec![
        node(NodeKind::File, 0..3, &[1]),
        node(NodeKind::Skipped, 0..3, &[]),
    ];
    hand_built("type a", nodes).check("type a");
}

#[test]
#[should_panic(expected = "the tree prints back the text")]
fn check_fails_on_another_text() {
    hand_built("say hello", vec![node(NodeKind::File, 0..3, &[])]).check("say jello");
}

#[test]
#[should_panic(expected = "the root covers every token")]
fn check_fails_on_a_root_that_misses_a_token() {
    hand_built("say hello", vec![node(NodeKind::File, 0..2, &[])]).check("say hello");
}
