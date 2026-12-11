use super::lexer::{Token, TokenKind};
use super::{DECLARATION_KEYWORDS, NodeId, NodeKind, Parse, Start, Tree, declaration_start, join};
use crate::problems::{Code, LineStarts, Location, Problem};

#[cfg(test)]
mod tests;

/// The words that start a function's header lines.
const HEADER_WORDS: [&str; 4] = ["uses", "fails", "requires", "ensures"];

/// The tokens after which a statement that `fam` doesn't read goes on over the end of its line.
/// The lexer gives each character of `==` or `&&` as a token of its own, so such an operator counts by its last one.
/// The list is wider than the language's operators, since unread text can't tell a `?` that ends a type from a ternary's. A statement that `fam` reads doesn't use it.
const GOES_ON_AFTER: [&str; 14] = [
    ",", "+", "-", "*", "/", "%", "=", "<", ">", "&", "|", "!", "?", ":",
];

/// The tree of `tokens`, the tokens of the source at `path` whose line starts are `lines`, and its problems in the order found.
pub(super) fn parse_file(path: &str, lines: &LineStarts, tokens: Vec<Token>) -> Parse {
    let mut parser = Parser {
        path,
        lines,
        tree: Tree::new(tokens),
        problems: Vec::new(),
        at: 0,
        place: Place::TopLevel,
    };
    parser.file();
    Parse {
        tree: parser.tree,
        problems: parser.problems,
    }
}

/// Walks a source's tokens front to back. It steps back only when a function ends, to the end of that function's last line with code.
struct Parser<'a> {
    path: &'a str,
    lines: &'a LineStarts,
    tree: Tree,
    problems: Vec<Problem>,
    /// The index of the next token, or the number of tokens at the end of the file.
    at: usize,
    place: Place,
}

/// Where the parser is, which says what a declaration line does there.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// At the top level, where `file` asks about each line itself.
    TopLevel,
    /// In a function, which the next declaration line ends.
    Function,
    /// At the first word of the declaration line that ended the function. The text to read ends there, as it does at the end of the file.
    CutOff,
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
        self.find(from, |token| token.kind == TokenKind::Newline)
    }

    /// The index of the first token at or after the one at `from` that is `wanted`, or the number of tokens.
    fn find(&self, from: usize, wanted: impl Fn(&Token) -> bool) -> usize {
        let mut rest = self.tree.tokens.iter().enumerate().skip(from);
        rest.find(|(_, token)| wanted(token))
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
            Some(keyword) => self.report_unread(self.at, &format!("`{keyword}` declarations")),
            None => self.report_unread(self.at, "`export`"),
        }
        Some(
            self.tree
                .add(self.tree.root(), NodeKind::Declaration, start),
        )
    }

    /// Reads a function from its keyword, the next token, to the end of its last line with code, and leaves the parser there.
    fn function(&mut self, start: usize) {
        let node = self.tree.add(self.tree.root(), NodeKind::Function, start);
        self.place = Place::Function;
        self.advance();
        if self.signature(node).is_err() {
            // The token found is never the body's `{`, so a `{` found is skipped with its block.
            let mut first = true;
            let opens_body = |token: &Token| {
                let opens = token.kind == TokenKind::OpenBrace && !first;
                first = false;
                opens
            };
            self.skip(node, outside_braces(opens_body));
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            self.body(node);
            if self.require_end(ends_line).is_err() {
                self.skip(node, ends_line);
            }
        }
        // `file` still has to read a declaration line that ended the function, and the comments above it.
        self.at = self.line_end(self.code_end());
        self.place = Place::TopLevel;
        self.tree.end(node, self.at);
    }

    /// Reads a function's name, parentheses, return type and header lines, up to the `{` of its body.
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
            self.unread(function, "header lines", |token| {
                token.kind == TokenKind::OpenBrace
            });
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            Ok(())
        } else {
            Err(self.expected("`{`"))
        }
    }

    fn parameters(&mut self, function: NodeId) -> Result<(), Unexpected> {
        let start = self.at;
        self.require(TokenKind::OpenParen, "`(`")?;
        let node = self.tree.add(function, NodeKind::Parameters, start);
        self.take_until(is_code);
        if self.peek() == Some(TokenKind::Name) {
            self.unread(node, "parameters", |token| {
                matches!(
                    token.kind,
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
            let ends = text_end(TokenKind::OpenBrace, &[]);
            self.unread(node, "this return type", ends);
        }
        self.end(node);
        named
    }

    /// Reads a body from its `{`, the next token, to its `}`. A body with no `}` runs to the end of the text to read.
    fn body(&mut self, function: NodeId) {
        let open = self.at;
        let node = self.tree.add(function, NodeKind::Body, open);
        self.advance();
        // Whether the last thing read was a `return` with an unclosed string, which may have taken the `}`.
        let mut unclosed = false;
        self.take_until(is_code);
        while !self.take(TokenKind::CloseBrace) {
            if self.peek().is_none() {
                if !unclosed {
                    self.expected_at(open, "`}` to close the body", None);
                }
                break;
            }
            let statement = self.statement(node);
            if statement.is_err() {
                self.skip(node, statement_end());
            }
            unclosed = statement.unwrap_or(false);
            self.take_until(is_code);
        }
        self.end(node);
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
        self.require_end(statement_end())?;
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
            _ => self.unread_statement(node, "anything but a string after `return`"),
        }
        self.end(node);
        value == Some(TokenKind::UnclosedString)
    }

    /// Takes unread text in a body up to where a statement ends. Text that ends at once gives nothing.
    fn unread_statement(&mut self, parent: NodeId, form: &str) {
        self.unread(parent, form, statement_end());
    }

    /// Takes text of a `form` that `fam` doesn't read yet into an `Unread` node, up to the first token that `ends` it, and reports it. Text that ends at once gives nothing.
    /// The caller has taken any spaces, line breaks and comments before the text, so the node starts with code.
    fn unread(&mut self, parent: NodeId, form: &str, ends: impl FnMut(&Token) -> bool) {
        let start = self.at;
        self.take_until(ends);
        if start < self.at {
            self.report_unread(start, form);
            let node = self.tree.add(parent, NodeKind::Unread, start);
            self.end(node);
        }
    }

    /// Takes text that can't be read into a `Skipped` node, from its first code to the first token that `ends` it. Text with no code in it gets no node.
    fn skip(&mut self, parent: NodeId, ends: impl FnMut(&Token) -> bool) {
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
        taken.rposition(is_code).map_or(0, |last| last + 1)
    }

    /// The next token, or `None` at the end of the text to read.
    fn next_token(&self) -> Option<&Token> {
        let token = self.tree.tokens.get(self.at);
        token.filter(|_| self.place != Place::CutOff)
    }

    /// The kind of the next token, or `None` at the end of the text to read.
    fn peek(&self) -> Option<TokenKind> {
        self.next_token().map(|token| token.kind)
    }

    /// The text of the next token when it is a name.
    fn next_name(&self) -> Option<&str> {
        self.next_token()
            .filter(|token| token.kind == TokenKind::Name)
            .map(|token| token.text.as_str())
    }

    /// Takes the next token, which the caller has seen. Code that reads a function takes tokens only here.
    /// After a line break in a function it asks about the next line. A declaration line there ends the text to read at its first word.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token follows, so one more is at most the length of the token list"
    )]
    fn advance(&mut self) {
        let line_break = self.peek() == Some(TokenKind::Newline);
        self.at += 1;
        if line_break
            && self.place == Place::Function
            && matches!(self.line().kind, LineKind::Code(Start::Strong))
        {
            self.at = self.find(self.at, |token| token.kind != TokenKind::Space);
            self.place = Place::CutOff;
        }
    }

    /// Takes the next token when it is of `kind`, and returns whether it was.
    fn take(&mut self, kind: TokenKind) -> bool {
        let found = self.peek() == Some(kind);
        if found {
            self.advance();
        }
        found
    }

    /// Takes tokens up to the first one that `ends` them or the end of the text to read. It asks `ends` once for each token, in order, so `ends` may count.
    fn take_until(&mut self, mut ends: impl FnMut(&Token) -> bool) {
        while self.next_token().is_some_and(|token| !ends(token)) {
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

    /// Takes spaces and tabs up to a token that `ends` the line or the end of the text to read, or reports that the line's end was expected.
    fn require_end(&mut self, ends: impl FnOnce(&Token) -> bool) -> Result<(), Unexpected> {
        self.take(TokenKind::Space);
        if self.next_token().is_none_or(ends) {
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

    /// Reports at the token at `index` that `what` was expected and a token of `kind`, or the end of the text to read, was found.
    fn expected_at(&mut self, index: usize, what: &str, kind: Option<TokenKind>) {
        let found = match kind {
            Some(kind) => kind_name(kind),
            None if self.place == Place::CutOff => "a declaration line",
            None => "the end of the file",
        };
        let reason = format!("Expected {what}, found {found}.");
        self.report(index, Code::Syntax, reason);
    }

    /// Reports the token at `index` as the start of a form that `fam` doesn't read yet.
    fn report_unread(&mut self, index: usize, form: &str) {
        let reason = format!("`fam` doesn't read {form} yet.");
        self.report(index, Code::Syntax, reason);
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
/// A run of lines that aren't declarations ends at any line that starts one, and a declaration at the next declaration line.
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
fn is_code(token: &Token) -> bool {
    !matches!(
        token.kind,
        TokenKind::Space | TokenKind::Newline | TokenKind::Comment
    )
}

/// Whether a token ends what a line holds: its line break, or a comment.
fn ends_line(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Newline | TokenKind::Comment)
}

/// What ends a statement: a `}` it didn't open, or the end of a line it doesn't go on over. Its own blocks are taken whole.
fn statement_end() -> impl FnMut(&Token) -> bool {
    outside_braces(text_end(TokenKind::CloseBrace, &GOES_ON_AFTER))
}

/// What ends text that may go on over several lines: a token of kind `closing`, or the end of a line.
/// The text goes on over a line's end while a `(` or `[` is open, or when its last code is one of `goes_on_after`.
/// It keeps the open brackets and the last code as it is asked, so each text needs a new one.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "`open` is at most the number of tokens, and it goes down only from above 0"
)]
fn text_end(closing: TokenKind, goes_on_after: &[&str]) -> impl FnMut(&Token) -> bool {
    let mut open = 0_usize;
    let mut goes_on = false;
    move |token| {
        if token.kind == closing || (ends_line(token) && !goes_on) {
            return true;
        }
        match token.text.as_str() {
            "(" | "[" => open += 1,
            ")" | "]" if open > 0 => open -= 1,
            // The string may have taken the closing brackets with it.
            _ if token.kind == TokenKind::UnclosedString => open = 0,
            _ => {}
        }
        if is_code(token) {
            goes_on = open > 0 || goes_on_after.contains(&token.text.as_str());
        }
        false
    }
}

/// What ends text that takes its blocks whole: the first token that `ends` it outside the text's own braces.
/// A `}` the text didn't open doesn't count. It asks `ends` only about tokens outside those braces.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "`depth` is at most the number of tokens, and it goes down only from above 0"
)]
fn outside_braces(mut ends: impl FnMut(&Token) -> bool) -> impl FnMut(&Token) -> bool {
    let mut depth = 0_usize;
    move |token| {
        if depth == 0 && ends(token) {
            return true;
        }
        match token.kind {
            TokenKind::OpenBrace => depth += 1,
            TokenKind::CloseBrace if depth > 0 => depth -= 1,
            _ => {}
        }
        false
    }
}

/// What a reason calls a token, by its kind and never by its text.
fn kind_name(kind: TokenKind) -> &'static str {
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
