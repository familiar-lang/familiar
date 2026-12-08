use std::iter::Peekable;
use std::str::CharIndices;

use super::{Start, declaration_start};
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

/// A space or a tab.
pub(super) fn is_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// A name starts with an ASCII letter.
pub(super) fn starts_name(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// A name goes on with ASCII letters and digits.
pub(super) fn continues_name(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// The tokens of `text`, whose texts join to `text`.
pub(super) fn lex(text: &str) -> Vec<Token> {
    Lexer::new(text).tokens()
}

/// The tokens of `text`, and how many bytes the searches for `*/` read.
#[cfg(test)]
pub(super) fn lex_counting(text: &str) -> (Vec<Token>, usize) {
    let mut lexer = Lexer::new(text);
    let tokens = lexer.tokens();
    (tokens, lexer.examined)
}

/// One pass over a text, front to back.
struct Lexer<'a> {
    text: &'a str,
    chars: Peekable<CharIndices<'a>>,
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
    fn rest(&mut self, first: char, text: &mut String) -> TokenKind {
        match first {
            ' ' | '\t' => {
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
                self.take_line(text);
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
            '=' if self.ahead_is("==") => {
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

    /// Takes characters into `text` up to the next line break or the end of the text.
    fn take_line(&mut self, text: &mut String) {
        while !self.at_line_break()
            && let Some((_, c)) = self.chars.next()
        {
            text.push(c);
        }
    }

    /// Whether the text ahead starts with `s`.
    fn ahead_is(&self, s: &str) -> bool {
        let mut ahead = self.chars.clone().map(|(_, c)| c);
        s.chars().all(|c| ahead.next() == Some(c))
    }

    /// Whether a line break, LF or CR LF, comes next.
    fn at_line_break(&self) -> bool {
        self.ahead_is("\n") || self.ahead_is("\r\n")
    }

    /// Takes a quoted text after its opening `quote`, up to its closing one or the end of its line, and returns whether it closed.
    /// A backslash takes the next character unless that starts a line break.
    fn quoted(&mut self, quote: char, text: &mut String) -> bool {
        while !self.at_line_break()
            && let Some((_, c)) = self.chars.next()
        {
            text.push(c);
            if c == quote {
                return true;
            }
            if c == '\\'
                && !self.at_line_break()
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
            if self.at_line_break() {
                if self.strong_line_follows() {
                    return;
                }
                self.take(text, '\r');
                self.take(text, '\n');
            } else if let Some((_, c)) = self.chars.next() {
                text.push(c);
            } else {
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

    /// Whether the line after the line break that comes next strongly starts a declaration.
    fn strong_line_follows(&self) -> bool {
        let mut ahead = self.chars.clone().map(|(_, c)| c);
        if ahead.next() == Some('\r') {
            ahead.next();
        }
        let line: String = ahead.take_while(|&c| c != '\n').collect();
        declaration_start(line.strip_suffix('\r').unwrap_or(&line)) == Start::Strong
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
