use std::iter::Peekable;
use std::str::CharIndices;

use super::{Start, continues_name, declaration_start, is_space, starts_name};
use crate::problems::after_byte_order_mark;

#[cfg(test)]
mod tests;

/// What a token is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(strum::EnumIter))]
pub(super) enum TokenKind {
    Space,
    Newline,
    Comment,
    Name,
    String,
    UnclosedString,
    OpenParen,
    CloseParen,
    OpenBrace,
    CloseBrace,
    Arrow,
    Semicolon,
    SingleQuoted,
    BlockComment,
    TripleEquals,
    ByteOrderMark,
    Unknown,
}

/// A token: its kind, where it starts as a byte offset in the source, and its own text.
pub(super) struct Token {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "nothing in `fam` reads a token's kind yet, and the tests do"
        )
    )]
    pub(super) kind: TokenKind,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "nothing in `fam` reads a token's start yet, and the tests do"
        )
    )]
    pub(super) start: usize,
    pub(super) text: String,
}

/// The tokens of `text`, whose texts join to `text`.
pub(super) fn lex(text: &str) -> Vec<Token> {
    Lexer::new(text).tokens()
}

/// A place in a text and the characters after it.
/// Helpers that read only characters take a cursor, so they also run on a copy that looks ahead.
type Cursor<'a> = Peekable<CharIndices<'a>>;

/// One pass over a text, front to back.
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
                start,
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
            tokens.push(Token { kind, start, text });
        }
        tokens
    }

    /// Takes the rest of the token that starts with `first` into `text`, and returns its kind.
    fn rest(&mut self, first: char, text: &mut String) -> TokenKind {
        let chars = &mut self.chars;
        match first {
            c if is_space(c) => {
                take_while(chars, text, is_space);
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
            ';' => TokenKind::Semicolon,
            '=' if take(chars, text, "==") => TokenKind::TripleEquals,
            c if starts_name(c) => {
                take_while(chars, text, continues_name);
                TokenKind::Name
            }
            _ => TokenKind::Unknown,
        }
    }

    /// Takes a block comment after its `/*`, up to the first `*/`.
    /// An unclosed one ends before the line break above the first later line that strongly starts a declaration, or at the end of the text.
    fn block_comment(&mut self, text: &mut String) {
        if self.close(text) {
            return;
        }
        loop {
            take_line(&mut self.chars, text);
            if strong_line_follows(&self.chars) || !take_line_break(&mut self.chars, text) {
                return;
            }
        }
    }

    /// Takes the rest of a block comment up to its `*/` into `text` when the text holds one, and returns whether it did.
    fn close(&mut self, text: &mut String) -> bool {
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

/// Takes `s` into `text` when the text at `cursor` starts with it, all of it or nothing, and returns whether it did.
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

fn take_while(cursor: &mut Cursor, text: &mut String, keep: fn(char) -> bool) {
    while let Some((_, c)) = cursor.next_if(|&(_, c)| keep(c)) {
        text.push(c);
    }
}

/// Takes the line break, LF or CR LF, that comes next at `cursor` into `text`, and returns whether one did.
fn take_line_break(cursor: &mut Cursor, text: &mut String) -> bool {
    take(cursor, text, "\n") || take(cursor, text, "\r\n")
}

fn at_line_break(cursor: &Cursor) -> bool {
    take_line_break(&mut cursor.clone(), &mut String::new())
}

/// Whether the line after the line break that comes next at `cursor` strongly starts a declaration. False at the end of the text.
fn strong_line_follows(cursor: &Cursor) -> bool {
    let mut ahead = cursor.clone();
    take_line_break(&mut ahead, &mut String::new());
    let mut line = String::new();
    take_line(&mut ahead, &mut line);
    declaration_start(&line) == Start::Strong
}

/// Takes characters at `cursor` into `text` up to the next line break or the end of the text.
fn take_line(cursor: &mut Cursor, text: &mut String) {
    while !at_line_break(cursor)
        && let Some((_, c)) = cursor.next()
    {
        text.push(c);
    }
}

/// Takes a quoted text after its opening `quote`, up to its closing one or the end of its line, and returns whether it closed.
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
