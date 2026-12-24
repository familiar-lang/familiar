use std::iter::Peekable;
use std::str::CharIndices;

use super::{Start, continues_name, declaration_start, is_space_or_tab, starts_name};
use crate::problems::after_byte_order_mark;

#[cfg(test)]
mod tests;

const RESERVED_WORDS: [&str; 16] = [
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

/// One that starts with another stands before it, since the first that fits is taken.
const COMPARISONS: [&str; 6] = ["==", "!=", "<=", "<", ">=", ">"];

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(strum::EnumIter))]
pub(crate) enum TokenKind {
    Space,
    Newline,
    Comment,
    Name,
    Reserved,
    Int,
    String,
    UnclosedString,
    OpenParen,
    CloseParen,
    OpenBrace,
    CloseBrace,
    Arrow,
    Colon,
    Comma,
    Equals,
    FatArrow,
    /// One of `COMPARISONS`.
    Comparison,
    Semicolon,
    SingleQuoted,
    BlockComment,
    TripleEquals,
    ByteOrderMark,
    /// A character of any other operator, a `.`, a `[`, a `]`, or a character that is no token of the language, such as `#`.
    Unknown,
}

pub(crate) struct Token {
    pub(super) kind: TokenKind,
    pub(super) byte_offset: usize,
    pub(crate) text: String,
}

/// The tokens' texts join to `text`.
pub(super) fn lex(text: &str) -> Vec<Token> {
    Lexer::new(text).tokens()
}

/// Helpers that read only characters take a cursor, so they also run on a copy that looks ahead.
type Cursor<'a> = Peekable<CharIndices<'a>>;

struct Lexer<'a> {
    text: &'a str,
    chars: Cursor<'a>,
    /// Whether a search for `*/` has failed. No `*/` lies past it, so later searches are skipped, which keeps lexing linear.
    unclosed: bool,
    #[cfg(test)]
    examined: usize,
}

impl<'a> Lexer<'a> {
    fn new(text: &'a str) -> Self {
        Self {
            text,
            chars: text.char_indices().peekable(),
            unclosed: false,
            #[cfg(test)]
            examined: 0,
        }
    }

    fn tokens(&mut self) -> Vec<Token> {
        let mut tokens = Vec::new();
        let (after_mark, _) = after_byte_order_mark(self.text.as_bytes());
        if after_mark > 0
            && let Some((start, mark)) = self.chars.next()
        {
            tokens.push(Token {
                kind: TokenKind::ByteOrderMark,
                byte_offset: start,
                text: mark.to_string(),
            });
        }
        while let Some(&(start, first)) = self.chars.peek() {
            let mut text = String::new();
            let kind = if take_line_break(&mut self.chars, &mut text) {
                TokenKind::Newline
            } else {
                self.chars.next();
                text.push(first);
                self.rest(first, &mut text)
            };
            tokens.push(Token {
                kind,
                byte_offset: start,
                text,
            });
        }
        tokens
    }

    /// `first` is already taken and in `text`.
    fn rest(&mut self, first: char, text: &mut String) -> TokenKind {
        let chars = &mut self.chars;
        match first {
            c if is_space_or_tab(c) => {
                take_while(chars, text, is_space_or_tab);
                TokenKind::Space
            }
            '"' => {
                if quoted(chars, text, '"') {
                    TokenKind::String
                } else {
                    TokenKind::UnclosedString
                }
            }
            '\'' => {
                quoted(chars, text, '\'');
                TokenKind::SingleQuoted
            }
            '/' if take(chars, text, "/") => {
                take_line(chars, text);
                TokenKind::Comment
            }
            '/' if take(chars, text, "*") => {
                self.block_comment(text);
                TokenKind::BlockComment
            }
            '(' => TokenKind::OpenParen,
            ')' => TokenKind::CloseParen,
            '{' => TokenKind::OpenBrace,
            '}' => TokenKind::CloseBrace,
            '-' if take(chars, text, ">") => TokenKind::Arrow,
            ':' => TokenKind::Colon,
            ',' => TokenKind::Comma,
            ';' => TokenKind::Semicolon,
            '=' if take(chars, text, "==") => TokenKind::TripleEquals,
            '=' if take(chars, text, ">") => TokenKind::FatArrow,
            _ if take_comparison(first, chars, text) => TokenKind::Comparison,
            '=' => TokenKind::Equals,
            c if c.is_ascii_digit() => {
                take_while(chars, text, |c| c.is_ascii_digit());
                TokenKind::Int
            }
            c if starts_name(c) => {
                take_while(chars, text, continues_name);
                if RESERVED_WORDS.contains(&text.as_str()) {
                    TokenKind::Reserved
                } else {
                    TokenKind::Name
                }
            }
            _ => TokenKind::Unknown,
        }
    }

    /// Starts after the `/*`, and ends at the first `*/`.
    /// An unclosed one ends before the line break above the next declaration line, or at the end of the text.
    fn block_comment(&mut self, text: &mut String) {
        if self.close_block_comment(text) {
            return;
        }
        loop {
            take_line(&mut self.chars, text);
            if declaration_line_follows(&self.chars) || !take_line_break(&mut self.chars, text) {
                return;
            }
        }
    }

    /// Takes the rest up to the first `*/` into `text` when the text holds one, and returns whether it did.
    fn close_block_comment(&mut self, text: &mut String) -> bool {
        if self.unclosed {
            return false;
        }
        let mut ahead = self.chars.clone();
        let mut held = String::new();
        let mut closed = false;
        while !closed && let Some((_, c)) = ahead.next() {
            held.push(c);
            closed = held.ends_with("*/");
        }
        #[cfg(test)]
        self.count(held.len());
        if closed {
            text.push_str(&held);
            self.chars = ahead;
        } else {
            self.unclosed = true;
        }
        closed
    }

    #[cfg(test)]
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the bytes read stay below `usize::MAX` for a test's text"
    )]
    fn count(&mut self, bytes: usize) {
        self.examined += bytes;
    }
}

/// Takes all of `s`, or leaves `cursor` and `text` unchanged.
fn take(cursor: &mut Cursor, text: &mut String, s: &str) -> bool {
    let mut ahead = cursor.clone();
    let found = s
        .chars()
        .all(|c| ahead.next().is_some_and(|(_, next)| next == c));
    if found {
        *cursor = ahead;
        text.push_str(s);
    }
    found
}

/// Like `take`, for one of `COMPARISONS` that starts with `first`, which is already taken.
fn take_comparison(first: char, cursor: &mut Cursor, text: &mut String) -> bool {
    let mut rests = COMPARISONS
        .iter()
        .filter_map(|operator| operator.strip_prefix(first));
    rests.any(|rest| take(cursor, text, rest))
}

fn take_while(cursor: &mut Cursor, text: &mut String, keep: fn(char) -> bool) {
    while let Some((_, c)) = cursor.next_if(|&(_, c)| keep(c)) {
        text.push(c);
    }
}

/// LF or CR LF, never a lone CR.
fn take_line_break(cursor: &mut Cursor, text: &mut String) -> bool {
    take(cursor, text, "\n") || take(cursor, text, "\r\n")
}

fn at_line_break(cursor: &Cursor) -> bool {
    take_line_break(&mut cursor.clone(), &mut String::new())
}

/// `cursor` is at a line break or the end of the text. False at the end of the text.
fn declaration_line_follows(cursor: &Cursor) -> bool {
    let mut ahead = cursor.clone();
    take_line_break(&mut ahead, &mut String::new());
    let mut line = String::new();
    take_line(&mut ahead, &mut line);
    declaration_start(&line) == Start::DeclarationLine
}

/// Leaves the line break that ends the line.
fn take_line(cursor: &mut Cursor, text: &mut String) {
    while !at_line_break(cursor)
        && let Some((_, c)) = cursor.next()
    {
        text.push(c);
    }
}

/// Starts after the opening `quote`, and ends at the closing one or the end of the line. Returns whether it closed.
/// A backslash takes the next character unless that starts a line break.
fn quoted(cursor: &mut Cursor, text: &mut String, quote: char) -> bool {
    while !at_line_break(cursor)
        && let Some((_, c)) = cursor.next()
    {
        text.push(c);
        if c == quote {
            return true;
        }
        if c == '\\'
            && !at_line_break(cursor)
            && let Some((_, escaped)) = cursor.next()
        {
            text.push(escaped);
        }
    }
    false
}
