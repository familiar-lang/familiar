use std::iter::Peekable;
use std::str::CharIndices;

use super::{Start, continues_name, declaration_start, is_space, starts_name};
use crate::problems::after_byte_order_mark;

#[cfg(test)]
mod tests;

/// What a token is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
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
        while let Some((start, first)) = self.chars.next() {
            let mut text = first.to_string();
            let kind = self.rest(first, &mut text);
            tokens.push(Token { kind, start, text });
        }
        tokens
    }

    /// Takes the rest of the token that starts with `first` into `text`, and returns its kind.
    /// A guard takes at most one character, since a guard that fails after taking one leaves it in a token of another arm's kind. A longer token looks ahead first, as `===` does.
    fn rest(&mut self, first: char, text: &mut String) -> TokenKind {
        match first {
            c if is_space(c) => {
                self.take_while(text, is_space);
                TokenKind::Space
            }
            '\n' => TokenKind::Newline,
            '\r' if self.take(text, '\n') => TokenKind::Newline,
            '"' => {
                if self.quoted('"', text) {
                    TokenKind::String
                } else {
                    TokenKind::UnclosedString
                }
            }
            '\'' => {
                self.quoted('\'', text);
                TokenKind::SingleQuoted
            }
            '/' if self.take(text, '/') => {
                take_line(&mut self.chars, text);
                TokenKind::Comment
            }
            '/' if self.take(text, '*') => {
                self.block_comment(text);
                TokenKind::BlockComment
            }
            '(' => TokenKind::OpenParen,
            ')' => TokenKind::CloseParen,
            '{' => TokenKind::OpenBrace,
            '}' => TokenKind::CloseBrace,
            '-' if self.take(text, '>') => TokenKind::Arrow,
            ';' => TokenKind::Semicolon,
            '=' if ahead_is(&self.chars, "==") => {
                self.take(text, '=');
                self.take(text, '=');
                TokenKind::TripleEquals
            }
            c if starts_name(c) => {
                self.take_while(text, continues_name);
                TokenKind::Name
            }
            _ => TokenKind::Unknown,
        }
    }

    /// Takes the next character into `text` when it is `c`, and returns whether it did.
    fn take(&mut self, text: &mut String, c: char) -> bool {
        let taken = self.chars.next_if(|&(_, next)| next == c).is_some();
        if taken {
            text.push(c);
        }
        taken
    }

    fn take_while(&mut self, text: &mut String, keep: fn(char) -> bool) {
        while let Some((_, c)) = self.chars.next_if(|&(_, c)| keep(c)) {
            text.push(c);
        }
    }

    /// Takes a quoted text after its opening `quote`, up to its closing one or the end of its line, and returns whether it closed.
    /// A backslash takes the next character unless that starts a line break.
    fn quoted(&mut self, quote: char, text: &mut String) -> bool {
        while !at_line_break(&self.chars)
            && let Some((_, c)) = self.chars.next()
        {
            text.push(c);
            if c == quote {
                return true;
            }
            if c == '\\'
                && !at_line_break(&self.chars)
                && let Some((_, escaped)) = self.chars.next()
            {
                text.push(escaped);
            }
        }
        false
    }

    /// Takes a block comment after its `/*`, up to the first `*/`.
    /// An unclosed one ends before the line break above the first later line that strongly starts a declaration, or at the end of the text.
    fn block_comment(&mut self, text: &mut String) {
        if self.close(text) {
            return;
        }
        loop {
            take_line(&mut self.chars, text);
            if !at_line_break(&self.chars) || self.strong_line_follows() {
                return;
            }
            take_line_break(&mut self.chars, text);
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

    /// Whether the line after the line break that comes next strongly starts a declaration.
    fn strong_line_follows(&self) -> bool {
        let mut ahead = self.chars.clone();
        take_line_break(&mut ahead, &mut String::new());
        let mut line = String::new();
        take_line(&mut ahead, &mut line);
        declaration_start(&line) == Start::Strong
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

/// Whether the text at `cursor` starts with `s`.
fn ahead_is(cursor: &Cursor, s: &str) -> bool {
    let mut ahead = cursor.clone().map(|(_, c)| c);
    s.chars().all(|c| ahead.next() == Some(c))
}

/// The line break, LF or CR LF, that comes next at `cursor`, if one does.
fn line_break_at(cursor: &Cursor) -> Option<&'static str> {
    ["\n", "\r\n"]
        .into_iter()
        .find(|line_break| ahead_is(cursor, line_break))
}

fn at_line_break(cursor: &Cursor) -> bool {
    line_break_at(cursor).is_some()
}

/// Takes the line break that comes next at `cursor` into `text`, if one does.
fn take_line_break(cursor: &mut Cursor, text: &mut String) {
    if let Some(line_break) = line_break_at(cursor) {
        text.extend(
            cursor
                .by_ref()
                .take(line_break.chars().count())
                .map(|(_, c)| c),
        );
    }
}

/// Takes characters at `cursor` into `text` up to the next line break or the end of the text.
fn take_line(cursor: &mut Cursor, text: &mut String) {
    while !at_line_break(cursor)
        && let Some((_, c)) = cursor.next()
    {
        text.push(c);
    }
}
