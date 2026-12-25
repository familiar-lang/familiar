use super::TokenKind::{
    Arrow, BlockComment, ByteOrderMark, CloseBrace, CloseParen, Comment, Comparison, Equals,
    FatArrow, Int, Name, Newline, OpenBrace, OpenParen, Reserved, Semicolon, SingleQuoted, Space,
    TripleEquals, UnclosedString, Unknown,
};
use super::{Lexer, RESERVED_WORDS, Token, TokenKind, lex};
use crate::syntax::tests::{INPUTS, RESERVED};

/// The tokens of `text`, and how many bytes the searches for `*/` read.
fn lex_counting(text: &str) -> (Vec<Token>, usize) {
    let mut lexer = Lexer::new(text);
    let tokens = lexer.tokens();
    (tokens, lexer.examined)
}

fn assert_lexes(text: &str, expected: &[(TokenKind, &str)]) {
    let tokens = lex(text);
    let found: Vec<_> = tokens
        .iter()
        .map(|token| (token.kind, token.text.as_str()))
        .collect();
    assert_eq!(found, expected, "{text:?}");
}

#[test]
fn lexing_keeps_every_character() {
    for text in INPUTS {
        let tokens = lex(text);
        let mut joined = String::new();
        for token in &tokens {
            assert_eq!(token.byte_offset, joined.len(), "{text:?}");
            joined.push_str(&token.text);
        }
        assert_eq!(joined, text);
    }
}

#[test]
fn habit_tokens_stay_whole() {
    assert_lexes(";", &[(Semicolon, ";")]);
    assert_lexes("'a b'", &[(SingleQuoted, "'a b'")]);
    assert_lexes("'open", &[(SingleQuoted, "'open")]);
    assert_lexes(
        "'a\nb'",
        &[
            (SingleQuoted, "'a"),
            (Newline, "\n"),
            (Name, "b"),
            (SingleQuoted, "'"),
        ],
    );
    assert_lexes("/* a\n b */", &[(BlockComment, "/* a\n b */")]);
    assert_lexes("/* open\n x", &[(BlockComment, "/* open\n x")]);
    assert_lexes(
        "/* a\nfunction f\n*/",
        &[(BlockComment, "/* a\nfunction f\n*/")],
    );
    assert_lexes("===", &[(TripleEquals, "===")]);
    assert_lexes("====", &[(TripleEquals, "==="), (Equals, "=")]);
}

#[test]
fn an_operator_is_one_token() {
    for operator in ["==", "!=", "<", "<=", ">", ">="] {
        assert_lexes(operator, &[(Comparison, operator)]);
    }
    assert_lexes("=", &[(Equals, "=")]);
    assert_lexes("=>", &[(FatArrow, "=>")]);
    assert_lexes("!==", &[(Comparison, "!="), (Equals, "=")]);
    assert_lexes("!", &[(Unknown, "!")]);
}

#[test]
fn an_unclosed_block_comment_stops_before_a_declaration_line() {
    assert_lexes(
        "/* a\nb\nfunction f() -> String\n",
        &[
            (BlockComment, "/* a\nb"),
            (Newline, "\n"),
            (Name, "function"),
            (Space, " "),
            (Name, "f"),
            (OpenParen, "("),
            (CloseParen, ")"),
            (Space, " "),
            (Arrow, "->"),
            (Space, " "),
            (Name, "String"),
            (Newline, "\n"),
        ],
    );
    assert_lexes(
        "/* a\r\n\r\ntest \"t\"",
        &[
            (BlockComment, "/* a\r\n"),
            (Newline, "\r\n"),
            (Name, "test"),
            (Space, " "),
            (TokenKind::String, "\"t\""),
        ],
    );
    assert_lexes(
        "/* a\nfunction (\nfunction",
        &[(BlockComment, "/* a\nfunction (\nfunction")],
    );
}

#[test]
fn a_block_comment_closes_at_the_first_star_slash_after_its_start() {
    assert_lexes("/*/ */x", &[(BlockComment, "/*/ */"), (Name, "x")]);
    assert_lexes("/**/", &[(BlockComment, "/**/")]);
    assert_lexes("/**/x", &[(BlockComment, "/**/"), (Name, "x")]);
    assert_lexes(
        "/* a /* b */x",
        &[(BlockComment, "/* a /* b */"), (Name, "x")],
    );
    assert_lexes(
        "/* a */x/* b */y",
        &[
            (BlockComment, "/* a */"),
            (Name, "x"),
            (BlockComment, "/* b */"),
            (Name, "y"),
        ],
    );
}

#[test]
fn searching_for_block_comment_ends_stays_linear() {
    let text = "/*\ntype a\n".repeat(5_000);
    let (tokens, examined) = lex_counting(&text);
    let comments = tokens
        .iter()
        .filter(|token| token.kind == BlockComment)
        .count();
    assert_eq!(comments, 5_000);
    assert!(
        examined <= text.len(),
        "the searches read {examined} bytes of {}",
        text.len()
    );
}

#[test]
fn a_comment_runs_to_the_end_of_its_line() {
    assert_lexes(
        "// a\nb",
        &[(Comment, "// a"), (Newline, "\n"), (Name, "b")],
    );
    assert_lexes(
        "// a\r\nb",
        &[(Comment, "// a"), (Newline, "\r\n"), (Name, "b")],
    );
    assert_lexes("// a\rb", &[(Comment, "// a\rb")]);
}

#[test]
fn a_string_closes_on_its_line() {
    assert_lexes("\"a\\\"b\"", &[(TokenKind::String, "\"a\\\"b\"")]);
    assert_lexes(
        "\"a\r\nb",
        &[(UnclosedString, "\"a"), (Newline, "\r\n"), (Name, "b")],
    );
    assert_lexes(
        "\"a\\\nb",
        &[(UnclosedString, "\"a\\"), (Newline, "\n"), (Name, "b")],
    );
    assert_lexes(
        "\"a\\\r\nb",
        &[(UnclosedString, "\"a\\"), (Newline, "\r\n"), (Name, "b")],
    );
    assert_lexes("'a\\'b'", &[(SingleQuoted, "'a\\'b'")]);
    assert_lexes("\"a\\\\\"", &[(TokenKind::String, "\"a\\\\\"")]);
    assert_lexes("\"it's\"", &[(TokenKind::String, "\"it's\"")]);
    assert_lexes("'say \"hi\"'", &[(SingleQuoted, "'say \"hi\"'")]);
    assert_lexes(
        "\"\"\"",
        &[(TokenKind::String, "\"\""), (UnclosedString, "\"")],
    );
}

#[test]
fn tabs_are_space() {
    assert_lexes("\t x\t", &[(Space, "\t "), (Name, "x"), (Space, "\t")]);
}

#[test]
fn a_unicode_space_is_unknown() {
    for space in ["\u{a0}", "\u{2003}"] {
        assert_lexes(space, &[(Unknown, space)]);
    }
}

#[test]
fn a_byte_order_mark_is_a_token_only_at_the_start() {
    assert_lexes("\u{feff}x", &[(ByteOrderMark, "\u{feff}"), (Name, "x")]);
    assert_lexes("x\u{feff}", &[(Name, "x"), (Unknown, "\u{feff}")]);
    assert_lexes(
        "\u{feff}\u{feff}",
        &[(ByteOrderMark, "\u{feff}"), (Unknown, "\u{feff}")],
    );
}

#[test]
fn a_name_with_a_wrong_character_is_one_token() {
    for name in ["_", "_1", "aé1", "é", "user_id", "a1", "a\u{663}"] {
        assert_lexes(name, &[(Name, name)]);
    }
}

#[test]
fn a_number_is_its_digits() {
    assert_lexes("42", &[(Int, "42")]);
    assert_lexes("1a", &[(Int, "1"), (Name, "a")]);
    assert_lexes("1.5", &[(Int, "1"), (Unknown, "."), (Int, "5")]);
    assert_lexes("1²", &[(Int, "1"), (Unknown, "²")]);
}

#[test]
fn a_reserved_word_is_a_token_of_its_own_kind_and_only_whole() {
    assert_eq!(RESERVED_WORDS.as_slice(), RESERVED);
    for word in RESERVED {
        assert_lexes(word, &[(Reserved, word)]);
    }
    for name in ["returns", "lets", "True"] {
        assert_lexes(name, &[(Name, name)]);
    }
}

#[test]
fn a_hangul_filler_is_no_part_of_a_name() {
    for filler in ["\u{115f}", "\u{1160}", "\u{3164}", "\u{ffa0}"] {
        assert_lexes(filler, &[(Unknown, filler)]);
        assert_lexes(
            &format!("a{filler}b"),
            &[(Name, "a"), (Unknown, filler), (Name, "b")],
        );
    }
}

#[test]
fn names_and_punctuation_are_tokens_and_other_characters_are_one_unknown_each() {
    assert_lexes("a\rb", &[(Name, "a"), (Unknown, "\r"), (Name, "b")]);
    assert_lexes("# a", &[(Unknown, "#"), (Space, " "), (Name, "a")]);
    assert_lexes("&&", &[(Unknown, "&"), (Unknown, "&")]);
    assert_lexes(
        "a1 {}-> - /",
        &[
            (Name, "a1"),
            (Space, " "),
            (OpenBrace, "{"),
            (CloseBrace, "}"),
            (Arrow, "->"),
            (Space, " "),
            (Unknown, "-"),
            (Space, " "),
            (Unknown, "/"),
        ],
    );
}
