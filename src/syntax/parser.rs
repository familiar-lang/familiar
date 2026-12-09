use super::lexer::{Token, TokenKind};
use super::{DECLARATION_KEYWORDS, NodeId, NodeKind, Parse, Start, Tree, declaration_start, join};
use crate::problems::{Code, LineStarts, Location, Problem};

#[cfg(test)]
mod tests;

/// The words that start a function's header lines.
const HEADER_WORDS: [&str; 4] = ["uses", "fails", "requires", "ensures"];

/// The tree of `tokens`, the tokens of the source at `path` whose line starts are `lines`, and its problems in the order found.
pub(super) fn parse_file(path: &str, lines: &LineStarts, tokens: Vec<Token>) -> Parse {
    let mut parser = Parser {
        path,
        lines,
        tree: Tree::new(tokens),
        problems: Vec::new(),
        at: 0,
    };
    parser.file();
    Parse {
        tree: parser.tree,
        problems: parser.problems,
    }
}

/// One pass over a source's tokens, front to back.
struct Parser<'a> {
    path: &'a str,
    lines: &'a LineStarts,
    tree: Tree,
    problems: Vec<Problem>,
    /// The index of the next token, or the number of tokens at the end of the file.
    at: usize,
}

/// A problem that says what was expected is reported at the next token, and the text from there can't be read.
struct Unexpected;

/// A line: the index of its line break, or the number of tokens, and what it holds.
struct Line {
    end: usize,
    kind: LineKind,
}

enum LineKind {
    /// Nothing, or only spaces and tabs.
    Blank,
    /// A `//` comment after any spaces and tabs.
    Comment,
    /// Anything else, and how it starts a declaration.
    Code(Start),
}

impl Parser<'_> {
    /// Reads every top-level line: it starts a declaration, stays in the one above, or belongs to a run of lines that aren't declarations, which is one problem.
    fn file(&mut self) {
        self.take(TokenKind::ByteOrderMark);
        // The last node, when the next line may stay in it.
        let mut open = None;
        // The first token of the comment lines right above the current line, with no blank line between.
        let mut comments = None;
        while self.peek().is_some() {
            let first = self.at;
            let line = self.line();
            match line.kind {
                LineKind::Blank => comments = None,
                LineKind::Comment => {
                    comments.get_or_insert(first);
                }
                LineKind::Code(start) => {
                    let above = comments.take();
                    if !open.is_some_and(|node| stays_in(self.tree.kind(node), start)) {
                        self.take(TokenKind::Space);
                        open = if start == Start::None {
                            self.report(self.at, Code::NotADeclaration, not_a_declaration_reason());
                            Some(self.tree.add(self.tree.root(), NodeKind::Skipped, first))
                        } else {
                            self.declaration(above.unwrap_or(first))
                        };
                    }
                    if let Some(node) = open {
                        self.tree.end(node, line.end);
                    }
                }
            }
            self.at = self.line_end(self.at);
            self.take(TokenKind::Newline);
        }
    }

    /// The line that starts at the next token. A block comment that spans line breaks belongs to the line it starts on.
    fn line(&self) -> Line {
        let end = self.line_end(self.at);
        let tokens = self.tree.tokens.iter().take(end).skip(self.at);
        let mut kinds = tokens.clone().map(|token| token.kind);
        let kind = match kinds.find(|&kind| kind != TokenKind::Space) {
            None => LineKind::Blank,
            Some(TokenKind::Comment) => LineKind::Comment,
            Some(_) => LineKind::Code(declaration_start(&join(tokens))),
        };
        Line { end, kind }
    }

    /// The index of the first line break at or after the token at `from`, or the number of tokens.
    fn line_end(&self, from: usize) -> usize {
        self.find(from, |kind| kind == TokenKind::Newline)
    }

    /// The index of the first token at or after the one at `from` whose kind is `wanted`, or the number of tokens.
    fn find(&self, from: usize, wanted: impl Fn(TokenKind) -> bool) -> usize {
        let mut rest = self.tree.tokens.iter().enumerate().skip(from);
        rest.find(|(_, token)| wanted(token.kind))
            .map_or(self.tree.tokens.len(), |(index, _)| index)
    }

    /// Reads the declaration whose first word is the next token, into a node that starts at the token `start`.
    /// Returns the node of a declaration `fam` doesn't read yet, since the lines below may stay in it.
    fn declaration(&mut self, start: usize) -> Option<NodeId> {
        if self.next_name() == Some("private") {
            self.advance();
            self.take(TokenKind::Space);
        }
        let word = self.next_name();
        if word == Some("function") {
            self.function(start);
            return None;
        }
        let keyword = DECLARATION_KEYWORDS
            .iter()
            .find(|&&keyword| word == Some(keyword));
        // The line starts a declaration, so a word here that isn't a keyword is `export`.
        match keyword {
            Some(keyword) => self.report_unread(&format!("`{keyword}` declarations")),
            None => self.report_unread("`export`"),
        }
        Some(
            self.tree
                .add(self.tree.root(), NodeKind::Declaration, start),
        )
    }

    /// Reads a function from its keyword, the next token, to the end of its last line with code.
    /// Leaves the parser on that line with no code left on it, or at the end of the file, since the caller goes on at the next line.
    fn function(&mut self, start: usize) {
        let node = self.tree.add(self.tree.root(), NodeKind::Function, start);
        self.advance();
        if self.signature(node).is_err() || self.body(node).is_err() {
            self.skip(node, |_| false);
        }
        if self.require_end(ends_line).is_err() {
            self.skip(node, |kind| kind == TokenKind::Newline);
        }
        self.tree.end(node, self.line_end(self.code_end()));
    }

    /// Reads a function's name, parentheses, return type and header lines.
    fn signature(&mut self, function: NodeId) -> Result<(), Unexpected> {
        self.take(TokenKind::Space);
        self.require(TokenKind::Name, "the function's name")?;
        self.take(TokenKind::Space);
        self.parameters(function)?;
        self.take(TokenKind::Space);
        if self.peek() == Some(TokenKind::Arrow) {
            self.return_type(function)?;
        }
        self.take_until(is_code);
        if self
            .next_name()
            .is_some_and(|name| HEADER_WORDS.contains(&name))
        {
            self.unread(function, "header lines", |kind| {
                kind == TokenKind::OpenBrace
            });
        }
        Ok(())
    }

    fn parameters(&mut self, function: NodeId) -> Result<(), Unexpected> {
        let start = self.at;
        self.require(TokenKind::OpenParen, "`(`")?;
        let node = self.tree.add(function, NodeKind::Parameters, start);
        self.take_until(is_code);
        if self.peek() == Some(TokenKind::Name) {
            self.unread(node, "parameters", |kind| {
                matches!(
                    kind,
                    TokenKind::CloseParen | TokenKind::Arrow | TokenKind::OpenBrace
                )
            });
        }
        let closed = self.require(TokenKind::CloseParen, "`)`");
        self.end(node);
        closed
    }

    /// Reads a return type from its `->`, the next token.
    fn return_type(&mut self, function: NodeId) -> Result<(), Unexpected> {
        let node = self.tree.add(function, NodeKind::ReturnType, self.at);
        self.advance();
        self.take(TokenKind::Space);
        let named = self.require(TokenKind::Name, "a type name after `->`");
        if named.is_ok() {
            self.take(TokenKind::Space);
            let ends = |kind| ends_line(kind) || kind == TokenKind::OpenBrace;
            if !self.peek().is_none_or(ends) {
                self.unread(node, "this return type", ends);
            }
        }
        self.end(node);
        named
    }

    /// Reads a body, its braces included. A body with no `}` runs to the end of the file.
    fn body(&mut self, function: NodeId) -> Result<(), Unexpected> {
        let open = self.at;
        self.require(TokenKind::OpenBrace, "`{`")?;
        let node = self.tree.add(function, NodeKind::Body, open);
        // Whether the last statement was a `return` with an unclosed string, which may have taken the `}`.
        let mut unclosed = false;
        self.take_until(is_code);
        while !self.take(TokenKind::CloseBrace) {
            if self.peek().is_none() {
                if !unclosed {
                    self.expected_at(open, "`}` to close the body", None);
                }
                break;
            }
            let Ok(string_unclosed) = self.statement(node) else {
                // The skip runs to the end of the file and may take the `}`, so a missing one isn't reported.
                self.skip(node, |_| false);
                break;
            };
            unclosed = string_unclosed;
            self.take_until(is_code);
        }
        self.end(node);
        Ok(())
    }

    /// Reads a statement from its first token, the next one, to where it ends. Returns whether it is a `return` with an unclosed string.
    fn statement(&mut self, body: NodeId) -> Result<bool, Unexpected> {
        let unclosed = match self.next_name() {
            Some("return") => self.return_statement(body),
            Some(_) => {
                self.unread_statement(body, "statements other than `return`");
                false
            }
            None => return Err(self.expected("a statement")),
        };
        self.require_end(ends_statement)?;
        Ok(unclosed)
    }

    /// Reads a `return`, the next token, and what it returns. Returns whether that is an unclosed string.
    fn return_statement(&mut self, body: NodeId) -> bool {
        let node = self.tree.add(body, NodeKind::Return, self.at);
        self.advance();
        self.take(TokenKind::Space);
        let value = self.peek();
        match value {
            Some(TokenKind::String) => self.leaf(node, NodeKind::String),
            Some(TokenKind::UnclosedString) => {
                let line_end = Some(TokenKind::Newline);
                self.expected_at(self.at, "the string's closing quote", line_end);
                self.leaf(node, NodeKind::Incomplete);
            }
            Some(kind) if !ends_statement(kind) => {
                self.unread_statement(node, "anything but a string after `return`");
            }
            _ => {}
        }
        self.end(node);
        value == Some(TokenKind::UnclosedString)
    }

    /// Takes unread text in a body up to where a statement ends outside the text's own braces.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "`depth` is at most the number of tokens, and a `}` at depth 0 ends the text"
    )]
    fn unread_statement(&mut self, parent: NodeId, form: &str) {
        let mut depth = 0_usize;
        self.unread(parent, form, |kind| {
            if depth == 0 && ends_statement(kind) {
                return true;
            }
            match kind {
                TokenKind::OpenBrace => depth += 1,
                TokenKind::CloseBrace => depth -= 1,
                _ => {}
            }
            false
        });
    }

    /// Reports `form` as one `fam` doesn't read yet, and takes it into an `Unread` node, up to the first token that `ends` it.
    fn unread(&mut self, parent: NodeId, form: &str, ends: impl FnMut(TokenKind) -> bool) {
        self.report_unread(form);
        let node = self.tree.add(parent, NodeKind::Unread, self.at);
        self.take_until(ends);
        self.end(node);
    }

    /// Takes text that can't be read into a `Skipped` node, from its first code to the first token that `ends` it. Text with no code in it gets no node.
    fn skip(&mut self, parent: NodeId, ends: impl FnMut(TokenKind) -> bool) {
        let from = self.at;
        self.take_until(ends);
        let start = self.find(from, is_code);
        if start < self.at {
            let node = self.tree.add(parent, NodeKind::Skipped, start);
            self.end(node);
        }
    }

    /// Takes the next token as a node of its own.
    fn leaf(&mut self, parent: NodeId, kind: NodeKind) {
        let node = self.tree.add(parent, kind, self.at);
        self.advance();
        self.end(node);
    }

    /// Ends a node inside a function with the last token taken that isn't a space, a line break or a comment.
    fn end(&mut self, node: NodeId) {
        self.tree.end(node, self.code_end());
    }

    /// The index after the last token taken that isn't a space, a line break or a comment.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token's index is below the length of the token list, so one more fits in `usize`"
    )]
    fn code_end(&self) -> usize {
        let mut taken = self.tree.tokens.iter().take(self.at);
        taken
            .rposition(|token| is_code(token.kind))
            .map_or(0, |last| last + 1)
    }

    /// The kind of the next token, or `None` at the end of the file.
    fn peek(&self) -> Option<TokenKind> {
        self.tree.tokens.get(self.at).map(|token| token.kind)
    }

    /// The text of the next token when it is a name.
    fn next_name(&self) -> Option<&str> {
        self.tree
            .tokens
            .get(self.at)
            .filter(|token| token.kind == TokenKind::Name)
            .map(|token| token.text.as_str())
    }

    /// Takes the next token, which the caller has seen.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token follows, so one more is at most the length of the token list"
    )]
    fn advance(&mut self) {
        self.at += 1;
    }

    /// Takes the next token when it is of `kind`, and returns whether it was.
    fn take(&mut self, kind: TokenKind) -> bool {
        let found = self.peek() == Some(kind);
        if found {
            self.advance();
        }
        found
    }

    /// Takes tokens up to the first one that `ends` them or the end of the file. It asks `ends` once for each token, in order, so `ends` may count.
    fn take_until(&mut self, mut ends: impl FnMut(TokenKind) -> bool) {
        while self.peek().is_some_and(|kind| !ends(kind)) {
            self.advance();
        }
    }

    /// Takes the next token when it is of `kind`, which a reason calls `what`, or reports that it was expected.
    fn require(&mut self, kind: TokenKind, what: &str) -> Result<(), Unexpected> {
        if self.take(kind) {
            Ok(())
        } else {
            Err(self.expected(what))
        }
    }

    /// Takes spaces and tabs up to a token that `ends` the line or the end of the file, or reports that the line's end was expected.
    fn require_end(&mut self, ends: fn(TokenKind) -> bool) -> Result<(), Unexpected> {
        self.take(TokenKind::Space);
        if self.peek().is_none_or(ends) {
            Ok(())
        } else {
            Err(self.expected("the end of the line"))
        }
    }

    /// Reports that `what` was expected at the next token.
    fn expected(&mut self, what: &str) -> Unexpected {
        self.expected_at(self.at, what, self.peek());
        Unexpected
    }

    /// Reports at the token at `index` that `what` was expected and a token of `kind`, or the end of the file, was found.
    fn expected_at(&mut self, index: usize, what: &str, kind: Option<TokenKind>) {
        let reason = format!("Expected {what}, found {}.", found(kind));
        self.report(index, Code::Syntax, reason);
    }

    /// Reports the next token as the start of a form that `fam` doesn't read yet.
    fn report_unread(&mut self, form: &str) {
        let reason = format!("`fam` doesn't read {form} yet.");
        self.report(self.at, Code::Syntax, reason);
    }

    /// Reports a problem at the token at `index`, or at the end of the file when no token is there.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "an offset in a source held in memory is below `usize::MAX`"
    )]
    fn report(&mut self, index: usize, code: Code, reason: String) {
        let tokens = &self.tree.tokens;
        let offset = match tokens.get(index) {
            Some(token) => token.start,
            None => tokens.last().map_or(0, |last| last.start + last.text.len()),
        };
        let location = Location::at(self.path, self.lines, offset);
        self.problems.push(Problem::new(code, location, reason));
    }
}

/// Whether a code line that starts a declaration as `start` stays in the last node, of kind `kind`.
/// A run of lines that aren't declarations ends at any declaration line, and a declaration at the next strong one.
fn stays_in(kind: NodeKind, start: Start) -> bool {
    if kind == NodeKind::Skipped {
        start == Start::None
    } else {
        start != Start::Strong
    }
}

/// The reason of a top-level line that isn't a declaration, which names every declaration keyword.
fn not_a_declaration_reason() -> String {
    let [rest @ .., last] = DECLARATION_KEYWORDS.map(|keyword| format!("`{keyword}`"));
    format!(
        "A top-level line starts a declaration: {} or {last}.",
        rest.join(", ")
    )
}

/// Whether a token is more than a space, a line break or a comment.
fn is_code(kind: TokenKind) -> bool {
    !matches!(
        kind,
        TokenKind::Space | TokenKind::Newline | TokenKind::Comment
    )
}

/// Whether a token ends what a line holds: its line break, or a comment.
fn ends_line(kind: TokenKind) -> bool {
    matches!(kind, TokenKind::Newline | TokenKind::Comment)
}

/// Whether a token ends a statement.
fn ends_statement(kind: TokenKind) -> bool {
    ends_line(kind) || kind == TokenKind::CloseBrace
}

/// What a reason calls the token found, by its kind and never by its text, or the end of the file.
fn found(kind: Option<TokenKind>) -> &'static str {
    let Some(kind) = kind else {
        return "the end of the file";
    };
    match kind {
        TokenKind::Space => "a space",
        TokenKind::Newline => "the end of the line",
        TokenKind::Comment => "a comment",
        TokenKind::Name => "a name",
        TokenKind::String => "a string",
        TokenKind::UnclosedString => "an unclosed string",
        TokenKind::OpenParen => "`(`",
        TokenKind::CloseParen => "`)`",
        TokenKind::OpenBrace => "`{`",
        TokenKind::CloseBrace => "`}`",
        TokenKind::Arrow => "`->`",
        TokenKind::Semicolon => "`;`",
        TokenKind::SingleQuoted => "a single-quoted string",
        TokenKind::BlockComment => "a block comment",
        TokenKind::TripleEquals => "`===`",
        TokenKind::ByteOrderMark => "a byte order mark",
        TokenKind::Unknown => "an unknown character",
    }
}
