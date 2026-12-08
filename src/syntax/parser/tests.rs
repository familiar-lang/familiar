use crate::problems::Code::NotADeclaration;
use crate::problems::{Code, Position, Problem};
use crate::syntax::NodeKind::{self, Skipped};
use crate::syntax::parse;
use crate::syntax::tests::PATH;
use crate::tests::HELLO;

/// The root's children after parsing `text`, each as its kind and its text, and the problems.
/// It also checks the tree's ranges, and that the tree prints back `text`.
fn parsed(text: &str) -> (Vec<(NodeKind, String)>, Vec<Problem>) {
    let parse = parse(PATH, text);
    let tree = parse.tree;
    tree.check_ranges();
    assert_eq!(tree.text(), text);
    let children = tree
        .children(tree.root())
        .iter()
        .map(|&id| (tree.kind(id), tree.text_of(id)))
        .collect();
    (children, parse.problems)
}

/// Each problem's code and position. Every problem in a source's text has a position.
fn found(problems: &[Problem]) -> Vec<(Code, Position)> {
    problems
        .iter()
        .map(|problem| (problem.code(), problem.position().unwrap()))
        .collect()
}

fn at(line: usize, column: usize) -> Position {
    Position::new(line, column)
}

/// The positions of the FAM0004 problems.
fn not_declarations(problems: &[Problem]) -> Vec<Position> {
    found(problems)
        .into_iter()
        .filter_map(|(code, position)| (code == NotADeclaration).then_some(position))
        .collect()
}

#[test]
fn a_top_level_line_that_isnt_a_declaration_is_one_problem() {
    let (children, problems) = parsed(&format!("say hello\n\n{HELLO}"));
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))]);
    assert_eq!(problems[0].path(), PATH);
    assert_eq!(children.len(), 2, "{children:?}");
    assert_eq!(children[0], (Skipped, "say hello".to_owned()));
    assert_ne!(children[1].0, Skipped);
    assert_eq!(children[1].1, HELLO.trim_end());
}

#[test]
fn lines_in_a_run_are_one_problem() {
    let (children, problems) = parsed("// above\nsay a\n\nsay b\n// x\nsay c\n// below\n");
    assert_eq!(found(&problems), [(NotADeclaration, at(2, 1))]);
    assert_eq!(
        children,
        [(Skipped, "say a\n\nsay b\n// x\nsay c".to_owned())]
    );
}

#[test]
fn a_problem_sits_at_the_first_token_after_spaces_and_tabs() {
    let (children, problems) = parsed(" \tsay hello\n");
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 3))]);
    assert_eq!(children, [(Skipped, " \tsay hello".to_owned())]);
}

#[test]
fn function_lines_start_declarations() {
    for text in [
        "function f() -> String\n{\n}\n",
        "private function f() -> String\n{\n}\n",
    ] {
        let (children, problems) = parsed(text);
        assert_eq!(not_declarations(&problems), [], "{text:?}");
        assert_eq!(children.len(), 1, "{text:?}");
        assert_ne!(children[0].0, Skipped, "{text:?}");
        assert_eq!(format!("{}\n", children[0].1), text);
    }
}

#[test]
fn a_keyword_alone_or_after_export_starts_a_declaration() {
    for text in [
        "function (\n{\n}\n",
        "export function f() -> String\n{\n}\n",
    ] {
        let (children, problems) = parsed(text);
        assert_eq!(not_declarations(&problems), [], "{text:?}");
        assert_eq!(children.len(), 1, "{text:?}");
        assert_ne!(children[0].0, Skipped, "{text:?}");
    }
}

#[test]
fn a_byte_order_mark_doesnt_hide_the_first_declaration() {
    for (text, declaration) in [
        (
            "\u{feff}function hello() -> String\n{\n}\n",
            "function hello() -> String\n{\n}",
        ),
        (
            "\u{feff}// c\nfunction f() -> String\n{\n}\n",
            "// c\nfunction f() -> String\n{\n}",
        ),
    ] {
        let (children, problems) = parsed(text);
        assert_eq!(not_declarations(&problems), [], "{text:?}");
        assert_eq!(children.len(), 1, "{text:?}");
        assert_ne!(children[0].0, Skipped, "{text:?}");
        assert_eq!(children[0].1, declaration);
    }
}

#[test]
fn an_empty_file_and_a_file_of_comments_are_clean() {
    for text in ["", "\n", " \t\n\n", "// a\n\n  // b\n", "\u{feff}// c"] {
        let (children, problems) = parsed(text);
        assert_eq!(found(&problems), Vec::new(), "{text:?}");
        assert!(children.is_empty(), "{text:?}: {children:?}");
    }
}

#[test]
fn a_node_ends_at_its_last_line_with_code() {
    let (children, problems) =
        parsed("function a() -> String\n{\n}\n// after a\n\nfunction b() -> String\n{\n}\n");
    assert_eq!(not_declarations(&problems), []);
    assert_eq!(children.len(), 2, "{children:?}");
    assert_ne!(children[0].0, Skipped);
    assert_eq!(children[0].1, "function a() -> String\n{\n}");
    assert_ne!(children[1].0, Skipped);
    assert_eq!(children[1].1, "function b() -> String\n{\n}");
}

#[test]
fn a_comment_at_the_end_of_a_nodes_last_line_belongs_to_it() {
    let (children, _) = parsed("say hello   // a note\n// below\n");
    assert_eq!(children, [(Skipped, "say hello   // a note".to_owned())]);
}

#[test]
fn a_declaration_holds_the_blank_lines_in_its_body() {
    let function = "function hello() -> String\n{\n    return \"a\"\n\n    return \"b\"\n}";
    let (children, problems) = parsed(&format!("{function}\n"));
    assert_eq!(not_declarations(&problems), []);
    assert_eq!(children.len(), 1, "{children:?}");
    assert_ne!(children[0].0, Skipped);
    assert_eq!(children[0].1, function);
}

#[test]
fn comments_directly_above_a_declaration_belong_to_it() {
    let (children, _) = parsed(&format!("say hello\n{HELLO}"));
    assert_eq!(children.len(), 2, "{children:?}");
    assert_eq!(children[0], (Skipped, "say hello".to_owned()));
    assert_ne!(children[1].0, Skipped);
    assert_eq!(children[1].1, HELLO.trim_end());

    let (children, _) = parsed(&format!("// Not its own.\n\n{HELLO}"));
    assert_eq!(children.len(), 1, "{children:?}");
    assert_ne!(children[0].0, Skipped);
    assert_eq!(children[0].1, HELLO.trim_end());

    let (children, _) = parsed("// one\n// two\nfunction f() -> String\n{\n}\n");
    assert_eq!(children.len(), 1, "{children:?}");
    assert_ne!(children[0].0, Skipped);
    assert!(
        children[0].1.starts_with("// one\n// two\n"),
        "{children:?}"
    );

    let (children, _) = parsed("// above\nsay hello\nfunction f() -> String\n{\n}\n");
    assert_eq!(children.len(), 2, "{children:?}");
    assert_eq!(children[0], (Skipped, "say hello".to_owned()));
    assert_ne!(children[1].0, Skipped);
    assert!(children[1].1.starts_with("function"), "{children:?}");
}

#[test]
fn a_comment_inside_a_run_stays_in_the_run() {
    let (children, _) = parsed("say a\n// x\nsay b\nfunction f() -> String\n{\n}\n");
    assert_eq!(children.len(), 2, "{children:?}");
    assert_eq!(children[0], (Skipped, "say a\n// x\nsay b".to_owned()));
    assert_ne!(children[1].0, Skipped);
    assert_eq!(children[1].1, "function f() -> String\n{\n}");
}

#[test]
fn a_last_line_without_a_line_break_is_read() {
    let (children, problems) = parsed("say hello");
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))]);
    assert_eq!(children, [(Skipped, "say hello".to_owned())]);

    let text = "function f() -> String\n{\n}";
    let (children, problems) = parsed(text);
    assert_eq!(not_declarations(&problems), []);
    assert_eq!(children.len(), 1, "{children:?}");
    assert_ne!(children[0].0, Skipped);
    assert_eq!(children[0].1, text);
}

#[test]
fn a_keyword_alone_ends_a_run() {
    let (children, problems) = parsed("say hello\nfunction (\n{\n}\n");
    assert_eq!(not_declarations(&problems), [at(1, 1)]);
    assert_eq!(children.len(), 2, "{children:?}");
    assert_eq!(children[0], (Skipped, "say hello".to_owned()));
    assert_ne!(children[1].0, Skipped);
}

#[test]
fn other_first_tokens_are_not_declarations() {
    for text in ["/* x */\n", "main x\n", "mcp x\n", "\u{feff}say hello\n"] {
        let (children, problems) = parsed(text);
        assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))], "{text:?}");
        assert_eq!(children.len(), 1, "{text:?}");
        assert_eq!(children[0].0, Skipped, "{text:?}");
    }
}

#[test]
fn a_declaration_line_inside_a_block_comment_starts_no_line() {
    let text = "/* old\nfunction hello() -> String\n*/\n";
    let (children, problems) = parsed(text);
    assert_eq!(found(&problems), [(NotADeclaration, at(1, 1))]);
    assert_eq!(
        children,
        [(Skipped, "/* old\nfunction hello() -> String\n*/".to_owned())]
    );
}

#[test]
fn a_comment_never_silences_a_problem() {
    let (_, problems) = parsed("// fam:ignore FAM0004\n// noqa\nsay x\n");
    let found = found(&problems);
    assert!(found.contains(&(NotADeclaration, at(3, 1))), "{found:?}");
}
