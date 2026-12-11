use strum::IntoEnumIterator;

use super::format;
use super::properties::{GAPS, SOURCES, check, is_gap, regapped, respaced, tokens};
use crate::problems::{Code, Problem};
use crate::syntax::{NodeKind, Step, TokenKind, parse};

/// The path every test parses its text at.
const PATH: &str = "test.fam";

/// The text in the one format, or `None` when it has a problem.
fn formatted(text: &str) -> Option<String> {
    format(&parse(PATH, text))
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
            "function f()\n{}\nfunction g()\n{}\n",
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
        assert_eq!(formatted(text).as_deref(), Some(expected), "{text:?}");
        assert!(check(text), "{text:?}");
    }
}

#[test]
fn a_source_with_any_problem_has_no_format() {
    for (text, code) in [
        ("say hello\r\n", Code::NotADeclaration),
        ("function f( {}\r\n", Code::Syntax),
    ] {
        let parsed = parse(PATH, text);
        let codes: Vec<_> = parsed.problems.iter().map(Problem::code).collect();
        assert_eq!(codes, [code], "{text:?}");
        assert_eq!(format(&parsed), None, "{text:?}");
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
        assert_eq!(formatted(source).as_deref(), Some(source));
        assert_eq!(regapped(source, &[]), source);
        assert!(check(source), "{source:?}");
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
            .filter(|&kind| !is_gap(kind))
            .collect();
        // The picks that gave a text with no problem somewhere that isn't right after a comment.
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
            // `check` asserts the properties itself. A text with a problem gives `false`, which is fine here.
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

/// Whether a source in `SOURCES` has the step `is_wanted` finds.
fn in_a_source(is_wanted: impl Fn(Step) -> bool) -> bool {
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
            | NodeKind::ReturnType
            | NodeKind::Body
            | NodeKind::Return
            | NodeKind::String => false,
        };
        let found = in_a_source(|step| step == Step::Enter(kind));
        assert_ne!(found, only_broken, "{kind:?}");
    }
}

#[test]
fn every_kind_of_token_is_in_a_source_or_only_in_broken_text() {
    for kind in TokenKind::iter() {
        let only_broken = match kind {
            TokenKind::UnclosedString
            | TokenKind::Semicolon
            | TokenKind::SingleQuoted
            | TokenKind::BlockComment
            | TokenKind::TripleEquals
            | TokenKind::Unknown => true,
            TokenKind::Space
            | TokenKind::Newline
            | TokenKind::Comment
            | TokenKind::Name
            | TokenKind::String
            | TokenKind::OpenParen
            | TokenKind::CloseParen
            | TokenKind::OpenBrace
            | TokenKind::CloseBrace
            | TokenKind::Arrow
            | TokenKind::ByteOrderMark => false,
        };
        let found = in_a_source(|step| matches!(step, Step::Token(found, _) if found == kind));
        assert_ne!(found, only_broken, "{kind:?}");
    }
}
