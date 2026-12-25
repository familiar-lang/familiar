use strum::IntoEnumIterator;

use super::format;
use super::properties::{
    GAPS, SOURCES, assert_program_and_format, check, is_space_or_newline, program, regapped,
    respaced, tokens,
};
use crate::problems::{Code, Position, Problem};
use crate::syntax::{NodeKind, Step, TokenKind, parse};
use crate::tests::files::{FILE_LIMIT, FORMATTED};

const PATH: &str = "test.fam";

/// `None` when `text` has a problem from parsing.
fn formatted(text: &str) -> Option<String> {
    format(&parse(PATH, text))
}

fn format_problem(text: &str) -> Option<Problem> {
    super::check(text, &parse(PATH, text))
}

/// Asserts that `text` is written as `expected`, and that it keeps the formatter's properties.
#[track_caller]
fn assert_formats(text: &str, expected: &str) {
    assert_eq!(formatted(text).as_deref(), Some(expected), "{text:?}");
    assert!(check(text), "{text:?}");
}

#[test]
fn format_writes_the_one_format() {
    for (text, expected) in [
        (
            "function hello() -> String {\n  return \"a\" }",
            "function hello() -> String\n{\n    return \"a\"\n}\n",
        ),
        (
            "private \t function f ( \n ) { }// x",
            "private function f()\n{} // x\n",
        ),
        (
            "function f ( // none\n\n    // yet\n) -> A\n{\n}\n",
            "function f( // none\n    // yet\n) -> A\n{}\n",
        ),
        (
            "function f() // a\n\n // b\n\n{ // c\n\n // d\n\n\n return \"a\" // e\n\n}\n",
            "function f() // a\n// b\n{ // c\n    // d\n\n    return \"a\" // e\n}\n",
        ),
        (
            "function f() {\n  // c\n}",
            "function f()\n{\n    // c\n}\n",
        ),
        ("function f() { // c\n}", "function f()\n{ // c\n}\n"),
        // A statement right after a statement.
        (
            "function f() { return \"a\"\n return \"b\" }",
            "function f()\n{\n    return \"a\"\n    return \"b\"\n}\n",
        ),
        // A call's arguments, on one line and on several.
        (
            "function f() { return g ( h( ),1 ,  a ) }",
            "function f()\n{\n    return g(h(), 1, a)\n}\n",
        ),
        (
            "function f() { return g(\nh(\n)\n,\n1) }",
            "function f()\n{\n    return g(h(), 1)\n}\n",
        ),
        // Parameters on one line, and on several.
        (
            "function f( a :Int,b:  Bool ) {}",
            "function f(a: Int, b: Bool)\n{}\n",
        ),
        ("function f(\na\n:\nInt\n) {}", "function f(a: Int)\n{}\n"),
        // A blank line above a `}` and inside `( )`, between two lines of the same depth.
        ("function f() { // c\n\n}", "function f()\n{ // c\n}\n"),
        (
            "function f(\n// a\n\n// b\n\n) {}",
            "function f(\n    // a\n    // b\n)\n{}\n",
        ),
        ("function f( // a\n\n) {}", "function f( // a\n)\n{}\n"),
        // Blank lines at the top level. The first text has a file's own comment.
        (
            "// The file.\n\n\n// Says f.\nfunction f() {}\n",
            "// The file.\n\n// Says f.\nfunction f()\n{}\n",
        ),
        (
            "// file\n\n\nfunction f() {}\n",
            "// file\n\nfunction f()\n{}\n",
        ),
        ("\n\n// a\r\n\r\n\r\n// b\r\n", "// a\n\n// b\n"),
        (
            "function f() {}\n\n\n// Says g.\nfunction g() {}\n",
            "function f()\n{}\n\n// Says g.\nfunction g()\n{}\n",
        ),
        (
            "function f()\n{\n}\nfunction g()\n{\n}",
            "function f()\n{}\n\nfunction g()\n{}\n",
        ),
        (
            "function f() {}\n// Says g.\nfunction g() {}",
            "function f()\n{}\n\n// Says g.\nfunction g()\n{}\n",
        ),
        (
            "function f() {} // x\nfunction g() {}",
            "function f()\n{} // x\n\nfunction g()\n{}\n",
        ),
        // A comment between two functions that belongs to neither.
        (
            "function f() {}\n// free\n\nfunction g() {}",
            "function f()\n{}\n// free\n\nfunction g()\n{}\n",
        ),
        // The end of a comment.
        ("// a  \r\r\n", "// a\n"),
        ("// a \t\r\n", "// a \t\n"),
        ("// a\t \n", "// a\t\n"),
        ("// a\u{a0}\n", "// a\u{a0}\n"),
        ("// a \r \n", "// a\n"),
        // Line breaks after the last line.
        ("// a\n\n \n", "// a\n"),
        // Files with no line.
        ("", ""),
        (" \n\n", ""),
        ("\u{feff}", "\u{feff}"),
        ("\u{feff} \n\n", "\u{feff}"),
        // After a byte order mark.
        ("\u{feff}\n\n// a\n", "\u{feff}// a\n"),
        ("\u{feff}// a\r\n", "\u{feff}// a\n"),
        ("\u{feff}function f() {}\n", "\u{feff}function f()\n{}\n"),
        (
            "\u{feff} \n// a\n\n\nfunction f() {}",
            "\u{feff}// a\n\nfunction f()\n{}\n",
        ),
    ] {
        assert_formats(text, expected);
    }
}

#[test]
fn each_statement_is_written_in_the_one_format() {
    for (statement, expected) in [
        ("return a==\n\n1", "    return a == 1"),
        ("return g(b\n\n== 1,\n2)", "    return g(b == 1, 2)"),
        ("let a =\n\n1", "    let a = 1"),
        ("a =\n2", "    a = 2"),
        (
            "if b{ return }\n\nelse if\tb\n{\n\n}\nelse\n\n{ }",
            "    if b {\n        return\n    } else if b {} else {}",
        ),
        (
            "if b // c\n\n{}\n\n// d\n\nelse // e\n\n// f\n\n{}",
            "    if b // c\n    {}\n    // d\n    else // e\n    // f\n    {}",
        ),
        // The statements in a block, and the ones after it.
        (
            "if b {\n\nlet a = 1\na = 2\n\n\n// c\nif b {} } else { if b {}\nif b {}\n\n}\nif b {}\n\nreturn",
            "    if b {\n        let a = 1\n        a = 2\n\n        // c\n        if b {}\n    } else {\n        if b {}\n        if b {}\n    }\n    if b {}\n\n    return",
        ),
    ] {
        assert_formats(
            &format!("function f()\n{{\n{statement}\n}}\n"),
            &format!("function f()\n{{\n{expected}\n}}\n"),
        );
    }
}

/// `project::write` refuses a text over the limit, so a source is never written with its end cut off.
#[test]
fn a_text_past_the_limit_is_never_cut_to_the_limit() {
    let at_limit = format!("// {}\n", "x".repeat(FILE_LIMIT - 4));
    let formatted = formatted(&format!("{at_limit}// a\n// b\n")).unwrap();
    assert!(formatted.len() > FILE_LIMIT, "{} bytes", formatted.len());
}

#[test]
fn a_source_with_a_problem_from_parsing_has_no_format() {
    for (text, code) in [
        ("say hello\r\n", Code::NotADeclaration),
        ("function f( {}\r\n", Code::Syntax),
        (
            "function f()\n{\n    if a {} else {} else {}\n}\n",
            Code::Syntax,
        ),
    ] {
        let parsed = parse(PATH, text);
        let codes: Vec<_> = parsed.problems.iter().map(Problem::code).collect();
        assert_eq!(codes, [code], "{text:?}");
        assert_eq!(format(&parsed), None, "{text:?}");
    }
}

#[test]
fn the_properties_refuse_a_text_with_a_problem_from_parsing() {
    for text in ["say hello\r\n", "function f( {}\r\n"] {
        assert!(!check(text), "{text:?}");
    }
}

#[test]
#[should_panic(expected = "the program of")]
fn the_properties_fail_on_a_text_that_says_something_else() {
    let f = parse(PATH, "function f()\n{}\n").tree;
    let g = "function g()\n{}\n";
    assert_program_and_format(g, &program(&f), g);
}

#[test]
fn a_format_problem_sits_at_the_first_line_fmt_would_change() {
    for (text, line, shown) in [
        (FORMATTED.replace('\n', "\r\n"), 1, "// Says hello."),
        (FORMATTED.trim_end_matches('\n').to_owned(), 5, "}"),
        (format!("{FORMATTED}\n"), 6, ""),
        (
            FORMATTED.replace("    return", "  return"),
            4,
            "    return \"Hello, world!\"",
        ),
        (
            "function f() -> String {\n    return \"a\"\n}\n".to_owned(),
            1,
            "function f() -> String",
        ),
        ("function f()\n{}\nfunction g()\n{}\n".to_owned(), 3, ""),
        ("// a\n\n\n// b\n".to_owned(), 3, "// b"),
        ("// a\n  \n// b\n".to_owned(), 2, ""),
        ("\u{feff}// a\r\n".to_owned(), 1, "// a"),
        ("\u{feff}\n\n".to_owned(), 1, ""),
        ("// a\u{a0} \n".to_owned(), 1, "// a\u{a0}"),
    ] {
        let problem = format_problem(&text).unwrap_or_else(|| panic!("no problem for {text:?}"));
        assert_eq!(
            (
                problem.code(),
                problem.path(),
                problem.position(),
                problem.formatted(),
                problem.reason(),
            ),
            (
                Code::Format,
                PATH,
                Some(Position::new(line, 1)),
                Some(shown),
                "Run `fam fmt`, which writes every file in the one format.",
            ),
            "{text:?}"
        );
    }
}

#[test]
fn there_is_a_format_problem_exactly_when_formatting_changes_the_text() {
    for source in SOURCES {
        let places = tokens(&parse(PATH, source).tree)
            .filter(|&(kind, _)| !is_space_or_newline(kind))
            .count();
        for place in 0..places {
            for pick in 0..=GAPS.len() {
                let mut choices = vec![0; place];
                choices.push(u8::try_from(pick).unwrap());
                let text = regapped(source, &choices);
                let problem = format_problem(&text);
                let changes = formatted(&text).is_some_and(|formatted| formatted != text);
                assert_eq!(problem.is_some(), changes, "{text:?}");
                let shown = problem.as_ref().and_then(Problem::formatted);
                assert!(!shown.unwrap_or_default().contains('\u{feff}'), "{text:?}");
            }
        }
    }
}

#[test]
fn a_line_too_long_to_break_stays_whole() {
    let long = "a".repeat(120);
    assert_eq!(
        formatted(&format!("function f() {{ return \"{long}\" }}")),
        Some(format!("function f()\n{{\n    return \"{long}\"\n}}\n"))
    );
}

#[test]
fn every_source_is_in_the_one_format_and_keeps_the_properties() {
    for source in SOURCES {
        assert_formats(source, source);
        assert_eq!(regapped(source, &[]), source);
    }
}

#[test]
fn other_gaps_between_tokens_keep_the_properties() {
    // Each byte that picks a gap, in the order of `GAPS`.
    let picks = || (1_u8..).take(GAPS.len());
    for source in SOURCES {
        let tree = parse(PATH, source).tree;
        let kinds: Vec<_> = tokens(&tree)
            .map(|(kind, _)| kind)
            .filter(|&kind| !is_space_or_newline(kind))
            .collect();
        // The picks that gave a text with no problem from parsing somewhere that isn't right after a comment.
        let mut held_anywhere = Vec::new();
        for (place, &kind) in kinds.iter().enumerate() {
            let kept = vec![0; place];
            let held: Vec<_> = picks()
                .filter(|&pick| check(&regapped(source, &[&kept[..], &[pick]].concat())))
                .collect();
            assert!(!held.is_empty(), "no gap parses at {place} in {source:?}");
            if kind != TokenKind::Comment {
                held_anywhere.extend(held);
            }
            // `check` asserts the properties itself. A text with a problem from parsing gives `false`, which is fine here.
            for first in picks() {
                for second in picks() {
                    check(&regapped(source, &[&kept[..], &[first, second]].concat()));
                }
            }
        }
        for (pick, gap) in picks().zip(GAPS) {
            assert!(
                held_anywhere.contains(&pick),
                "{gap:?} parses nowhere in {source:?}"
            );
        }
    }
}

#[test]
fn regapped_puts_the_picked_gap_after_a_token() {
    for (pick, gap) in (1_u8..).zip(GAPS) {
        assert_eq!(regapped("x", &[pick]), format!("x{gap}"), "{pick}");
        assert_eq!(regapped("// a\r\n", &[pick]), "// a\n", "{pick}");
    }
    let past = u8::try_from(GAPS.len() + 1).unwrap();
    for pick in [0, past] {
        assert_eq!(regapped("x\n", &[pick]), "x\n", "{pick}");
    }
    // Each byte is for its own token.
    assert_eq!(regapped("( )", &[0, 3]), "( )\t ");
    assert_eq!(regapped("( )", &[1, 0]), "()");
}

#[test]
fn respaced_puts_nothing_or_a_space_and_a_tab_between_tokens() {
    let source = SOURCES[2];
    assert_eq!(
        respaced(&parse(PATH, source).tree),
        [
            source,
            "\u{feff} \t// marked\n \tfunction m \t( \t) \t\n \t{ \t} \t\n"
        ]
    );
}

fn in_sources(is_wanted: impl Fn(Step) -> bool) -> bool {
    SOURCES
        .iter()
        .any(|source| parse(PATH, source).tree.walk().any(&is_wanted))
}

#[test]
fn every_kind_of_node_is_in_a_source_or_only_in_broken_text() {
    for kind in NodeKind::iter() {
        let only_broken = match kind {
            NodeKind::Declaration | NodeKind::Incomplete | NodeKind::Unread | NodeKind::Skipped => {
                true
            }
            NodeKind::File
            | NodeKind::Function
            | NodeKind::Parameters
            | NodeKind::Parameter
            | NodeKind::ReturnType
            | NodeKind::Body
            | NodeKind::Return
            | NodeKind::Let
            | NodeKind::Reassignment
            | NodeKind::If
            | NodeKind::Block
            | NodeKind::Else
            | NodeKind::Name
            | NodeKind::Int
            | NodeKind::Bool
            | NodeKind::String
            | NodeKind::Call
            | NodeKind::Comparison => false,
        };
        let found = in_sources(|step| step == Step::Enter(kind));
        assert_ne!(found, only_broken, "{kind:?}");
    }
}

#[test]
fn every_kind_of_token_is_in_a_source_or_only_in_broken_text() {
    for kind in TokenKind::iter() {
        let only_broken = match kind {
            TokenKind::UnclosedString
            | TokenKind::FatArrow
            | TokenKind::Semicolon
            | TokenKind::SingleQuoted
            | TokenKind::BlockComment
            | TokenKind::TripleEquals
            | TokenKind::Unknown => true,
            TokenKind::Space
            | TokenKind::Newline
            | TokenKind::Comment
            | TokenKind::Name
            | TokenKind::Reserved
            | TokenKind::Int
            | TokenKind::String
            | TokenKind::OpenParen
            | TokenKind::CloseParen
            | TokenKind::OpenBrace
            | TokenKind::CloseBrace
            | TokenKind::Arrow
            | TokenKind::Colon
            | TokenKind::Comma
            | TokenKind::Equals
            | TokenKind::Comparison
            | TokenKind::ByteOrderMark => false,
        };
        let found = in_sources(|step| matches!(step, Step::Token(found, _) if found == kind));
        assert_ne!(found, only_broken, "{kind:?}");
    }
}
