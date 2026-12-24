use std::collections::BTreeSet;

use super::lexer::{Token, TokenKind};
use super::{
    DECLARATION_KEYWORDS, NodeId, NodeKind, Start, Tree, declaration_start, is_code, join,
};
use crate::problems::{Code, LineStarts, Location, Problem, listed};

#[cfg(test)]
mod tests;

const HEADER_WORDS: [&str; 4] = ["uses", "fails", "requires", "ensures"];

/// The tokens after which a statement that `fam` doesn't read goes on over the end of its line.
/// The lexer gives each character of `==` or `&&` as a token of its own, so such an operator counts by its last one.
/// The list is wider than the language's operators, since unread text can't tell a `?` that ends a type from a ternary's.
const GOES_ON_AFTER: [&str; 14] = [
    ",", "+", "-", "*", "/", "%", "=", "<", ">", "&", "|", "!", "?", ":",
];

/// The problems are in the order found.
pub(super) fn parse_file(
    path: &str,
    lines: &LineStarts,
    tokens: Vec<Token>,
) -> (Tree, Vec<Problem>) {
    let mut parser = Parser {
        path,
        lines,
        tree: Tree::new(tokens),
        problems: Vec::new(),
        next_token_index: 0,
        place: Place::TopLevel,
        reserved_names: BTreeSet::new(),
    };
    parser.file();
    (parser.tree, parser.problems)
}

/// Steps back only when a function ends, to the end of that function's last line with code.
struct Parser<'a> {
    path: &'a str,
    lines: &'a LineStarts,
    tree: Tree,
    problems: Vec<Problem>,
    /// At the end of the file, the number of tokens.
    next_token_index: usize,
    place: Place,
    /// The reserved words that are names of parameters in the function being read, or may be, in the text of its first lines that was skipped.
    reserved_names: BTreeSet<String>,
}

/// Says what a declaration line does where the parser is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// `file` asks about each line itself.
    TopLevel,
    /// The next declaration line ends the function.
    Function,
    /// At the first word of the declaration line that ended the function. The text to read ends there, as it does at the end of the file.
    CutOff,
}

/// A problem that says what was expected is reported at the next token, and the text from there can't be read.
struct Unexpected;

struct Line {
    /// The index of its line break, or the number of tokens.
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
            let first = self.next_token_index;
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
                            self.report(
                                self.next_token_index,
                                Code::NotADeclaration,
                                not_a_declaration_reason(),
                            );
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
            self.next_token_index = self.line_end(self.next_token_index);
            self.take(TokenKind::Newline);
        }
    }

    /// The line that starts at the next token. A block comment that spans line breaks belongs to the line it starts on.
    fn line(&self) -> Line {
        let end = self.line_end(self.next_token_index);
        let tokens = self
            .tree
            .tokens
            .iter()
            .take(end)
            .skip(self.next_token_index);
        let mut kinds = tokens.clone().map(|token| token.kind);
        let kind = match kinds.find(|&kind| kind != TokenKind::Space) {
            None => LineKind::Blank,
            Some(TokenKind::Comment) => LineKind::Comment,
            Some(_) => LineKind::Code(declaration_start(&join(tokens))),
        };
        Line { end, kind }
    }

    /// Starts at the token at `from`, and gives the number of tokens when there is no line break.
    fn line_end(&self, from: usize) -> usize {
        self.find(from, |token| token.kind == TokenKind::Newline)
    }

    /// Starts at the token at `from`, and gives the number of tokens when none is `wanted`.
    fn find(&self, from: usize, wanted: impl Fn(&Token) -> bool) -> usize {
        let mut rest = self.tree.tokens.iter().enumerate().skip(from);
        rest.find(|(_, token)| wanted(token))
            .map_or(self.tree.tokens.len(), |(index, _)| index)
    }

    /// The next token is the declaration's first word, and its node starts at the token `start`.
    /// Returns the node of a declaration `fam` doesn't read yet, since the lines below may stay in it.
    fn declaration(&mut self, start: usize) -> Option<NodeId> {
        if self.next_word() == Some("private") {
            self.advance();
            self.take(TokenKind::Space);
        }
        let word = self.next_word();
        if word == Some("function") {
            self.function(start);
            return None;
        }
        let keyword = DECLARATION_KEYWORDS
            .iter()
            .find(|&&keyword| word == Some(keyword));
        // The line starts a declaration, so a word here that isn't a keyword is `export`.
        match keyword {
            Some(keyword) => {
                self.report_unread(self.next_token_index, &format!("`{keyword}` declarations"));
            }
            None => self.report_unread(self.next_token_index, "`export`"),
        }
        Some(
            self.tree
                .add(self.tree.root(), NodeKind::Declaration, start),
        )
    }

    /// The next token is the keyword. Leaves the parser at the end of the function's last line with code.
    fn function(&mut self, start: usize) {
        let node = self.tree.add(self.tree.root(), NodeKind::Function, start);
        self.place = Place::Function;
        self.advance();
        if self.signature(node).is_err() {
            // The token found is never the body's `{`, so a `{` found is skipped with its block.
            let found_brace = self.peek() == Some(TokenKind::OpenBrace);
            let from = self.next_token_index;
            self.skip(node, outside_braces(opens_body(!found_brace)));
            // The text skipped may hold parameters, so each reserved word in it may be a name.
            let taken = self.tree.tokens.iter().take(self.next_token_index);
            for token in taken.skip(from) {
                if token.kind == TokenKind::Reserved {
                    self.reserved_names.insert(token.text.clone());
                }
            }
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            self.body(node);
            if self.require_end(ends_line).is_err() {
                // Not `skip`: the function ends with this line, so the line below is a top-level line.
                let start = self.next_token_index;
                self.take_until(ends_line);
                let skipped = self.tree.add(node, NodeKind::Skipped, start);
                self.end(skipped);
            }
        }
        // `file` still has to read a declaration line that ended the function, and the comments above it.
        self.next_token_index = self.line_end(self.code_end());
        self.place = Place::TopLevel;
        self.tree.end(node, self.next_token_index);
    }

    /// Reads from the function's name up to the `{` of its body.
    fn signature(&mut self, function: NodeId) -> Result<(), Unexpected> {
        self.take(TokenKind::Space);
        let name = self.name(
            "the function's name",
            |token| token.kind != TokenKind::Space,
            TokenKind::OpenParen,
        );
        // The function's own name isn't a value, and the names before it are another function's.
        self.reserved_names.clear();
        name?;
        self.parameters(function)?;
        self.take(TokenKind::Space);
        if self.peek() == Some(TokenKind::Arrow) {
            self.return_type(function)?;
        } else if self.next_token().is_some_and(|token| {
            !ends_line(token) && !starts_header_line(token) && token.kind != TokenKind::OpenBrace
        }) {
            return Err(self.expected("`->` and a type, or `{`"));
        }
        self.take_until(is_code);
        if self.next_token().is_some_and(starts_header_line) {
            self.unread(self.next_token_index, function, "header lines", |token| {
                token.kind == TokenKind::OpenBrace
            });
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            Ok(())
        } else {
            Err(self.expected("`{`"))
        }
    }

    /// Takes the name a declaration or a parameter gives, and what stands after it up to a token that `ends_gap`.
    /// A reserved word is taken too, and is a problem when `followed_by` comes next. When something else does, the caller finds that and reports it.
    fn name(
        &mut self,
        what: &str,
        ends_gap: fn(&Token) -> bool,
        followed_by: TokenKind,
    ) -> Result<(), Unexpected> {
        let index = self.next_token_index;
        let reserved = self
            .next_token()
            .filter(|token| token.kind == TokenKind::Reserved)
            .map(|token| token.text.clone());
        if reserved.is_some() {
            self.advance();
        } else {
            self.require(TokenKind::Name, what)?;
        }
        self.take_until(ends_gap);
        if let Some(word) = reserved {
            if self.peek() == Some(followed_by) {
                let reason =
                    format!("`{word}` is a reserved word, so nothing can have it as its name.");
                self.report(index, Code::ReservedWord, reason);
            }
            self.reserved_names.insert(word);
        }
        Ok(())
    }

    fn parameters(&mut self, function: NodeId) -> Result<(), Unexpected> {
        let start = self.next_token_index;
        self.require(TokenKind::OpenParen, "`(`")?;
        let node = self.tree.add(function, NodeKind::Parameters, start);
        self.take_until(is_code);
        let has_parameter = self.next_word().is_some();
        let closed = if has_parameter {
            self.parameter_list(node)
        } else {
            self.require(TokenKind::CloseParen, "a parameter's name or `)`")
        };
        self.end(node);
        if has_parameter {
            let tokens = self.tree.tokens.iter().enumerate();
            let mut list = tokens.take(self.code_end()).skip(start);
            if let Some((index, _)) = list.find(|(_, token)| token.kind == TokenKind::Comment) {
                self.report_unread(index, "a comment beside parameters");
            }
        }
        closed
    }

    /// The next token is the first parameter's name.
    fn parameter_list(&mut self, parameters: NodeId) -> Result<(), Unexpected> {
        self.parameter(parameters)?;
        while self.comma() {
            self.parameter(parameters)?;
        }
        self.require(TokenKind::CloseParen, "`,` or `)`")
    }

    /// The next token is the code after an item of a list. Takes a comma there, and what stands between it and the next code. Returns whether an item has to follow.
    fn comma(&mut self) -> bool {
        let index = self.next_token_index;
        if !self.take(TokenKind::Comma) {
            return false;
        }
        self.take_until(is_code);
        let last = self.peek() == Some(TokenKind::CloseParen);
        if last {
            self.report_unread(index, "a comma after the last item");
        }
        !last
    }

    fn parameter(&mut self, parameters: NodeId) -> Result<(), Unexpected> {
        let start = self.next_token_index;
        self.name("a parameter's name", is_code, TokenKind::Colon)?;
        let node = self.tree.add(parameters, NodeKind::Parameter, start);
        let read = self.parameter_type(node);
        self.end(node);
        read
    }

    /// Leaves the parser at the code after the type.
    fn parameter_type(&mut self, parameter: NodeId) -> Result<(), Unexpected> {
        self.require(TokenKind::Colon, "`:` and the parameter's type")?;
        self.take_until(is_code);
        if !self.type_start() {
            return Err(self.expected("a type name"));
        }
        self.take_until(is_code);
        if matches!(self.peek(), Some(TokenKind::OpenParen | TokenKind::Unknown)) {
            self.unread(
                self.next_token_index,
                parameter,
                "this parameter",
                type_end(),
            );
        }
        Ok(())
    }

    /// Takes the name a type starts with, and leaves a `(` to the caller. Returns whether a type starts here.
    fn type_start(&mut self) -> bool {
        self.take(TokenKind::Name) || self.peek() == Some(TokenKind::OpenParen)
    }

    /// The next token is the `->`.
    fn return_type(&mut self, function: NodeId) -> Result<(), Unexpected> {
        let node = self
            .tree
            .add(function, NodeKind::ReturnType, self.next_token_index);
        self.advance();
        self.take(TokenKind::Space);
        if !self.type_start() {
            self.end(node);
            return Err(self.expected("a type name after `->`"));
        }
        self.take(TokenKind::Space);
        let after_name = self.next_token_index;
        self.take_to_code(|token| token.text == "|");
        let ends = text_end(TokenKind::OpenBrace, &[]);
        self.unread(after_name, node, "this return type", ends);
        self.end(node);
        Ok(())
    }

    /// The next token is the `{`. A body with no `}` runs to the end of the text to read.
    fn body(&mut self, function: NodeId) {
        let open = self.next_token_index;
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
            unclosed = self.statement(node);
            self.take_until(is_code);
        }
        self.end(node);
    }

    /// Returns whether the statement is a `return` with an unclosed string.
    fn statement(&mut self, body: NodeId) -> bool {
        match self.next_word() {
            Some("return") => return self.return_statement(body),
            Some("else" | "in" | "true" | "false" | "none") | None => {
                self.expected("a statement");
                self.skip(body, statement_end());
            }
            Some(_) => self.unread_statement(body, "statements other than `return`"),
        }
        false
    }

    /// The next token is the `return`. Returns whether what it returns is an unclosed string.
    fn return_statement(&mut self, body: NodeId) -> bool {
        let node = self.tree.add(body, NodeKind::Return, self.next_token_index);
        self.advance();
        self.take(TokenKind::Space);
        let unclosed = self.peek() == Some(TokenKind::UnclosedString);
        if !self.next_token().is_none_or(statement_end()) {
            self.last_expression(node);
        }
        self.end(node);
        unclosed
    }

    /// Reads the expression a statement ends with, to the end of the statement.
    fn last_expression(&mut self, parent: NodeId) {
        if self.expression(parent) {
            self.rest_of_value(parent);
        }
    }

    /// Reads one expression into a node, `parent`'s last child, and reports what is wrong with it.
    /// Returns whether text after it may go on from it. When none may, the text up to the end of the statement is taken.
    fn expression(&mut self, parent: NodeId) -> bool {
        let first = self.next_token();
        // What is right after it, such as the exponent of `1e-9` or the `.` of `a.b`.
        let mut ahead = self.tree.tokens.iter().skip(self.next_token_index);
        let second = ahead.nth(1).map_or("", |token| token.text.as_str());
        // `None` for a form that isn't read.
        let value = match first.map(|token| (token.kind, token.text.as_str())) {
            _ if self.is_reserved_name() => Some(NodeKind::Incomplete),
            Some((TokenKind::String, _)) => Some(NodeKind::String),
            Some((TokenKind::Int, _)) if !second.starts_with(['e', 'E']) => Some(NodeKind::Int),
            Some((TokenKind::Reserved, "true" | "false")) => Some(NodeKind::Bool),
            Some((TokenKind::Name, _)) if second != "." => Some(NodeKind::Name),
            Some((TokenKind::UnclosedString, _)) => {
                let line_end = Some(TokenKind::Newline);
                self.expected_at(
                    self.next_token_index,
                    "the string's closing quote",
                    line_end,
                );
                self.leaf(parent, NodeKind::Incomplete);
                return false;
            }
            Some(
                (TokenKind::Int | TokenKind::Name, _)
                | (TokenKind::Reserved, "match" | "try" | "none"),
            ) => None,
            _ if first.is_some_and(starts_unread) => None,
            _ => {
                self.expected("a value");
                self.skip(parent, statement_end());
                return false;
            }
        };
        let Some(kind) = value else {
            self.unread_statement(parent, "this expression");
            return false;
        };
        self.leaf(parent, kind);
        true
    }

    /// The value is `parent`'s last child. Text that goes on from it, on its line or below, is one problem, and goes into one `Unread` node with the value.
    fn rest_of_value(&mut self, parent: NodeId) {
        self.take(TokenKind::Space);
        if self.next_token().is_some_and(starts_unread) {
            self.report_unread(self.next_token_index, "this expression");
        } else if self.require_end(statement_end()).is_ok() {
            if !self.take_to_code(goes_on_from_value) {
                return;
            }
            let ahead = self.tree.tokens.iter().skip(self.next_token_index);
            let start = join(ahead.take(2));
            if start.starts_with('.') || start.starts_with("?.") {
                self.report_unread(self.next_token_index, "this expression");
            } else {
                self.expected("a statement");
            }
        }
        let node = self.tree.wrap_last(parent, NodeKind::Unread);
        self.take_text(statement_end());
        self.end(node);
    }

    fn unread_statement(&mut self, parent: NodeId, form: &str) {
        self.unread(self.next_token_index, parent, form, statement_end());
    }

    /// The text goes into an `Unread` node and is reported at the token at `at`. Text that ends at once gives nothing.
    /// The caller has taken any spaces, line breaks and comments before the text, so the node starts with code.
    fn unread(&mut self, at: usize, parent: NodeId, form: &str, ends: impl FnMut(&Token) -> bool) {
        let start = self.next_token_index;
        self.take_text(ends);
        if start < self.next_token_index {
            self.report_unread(at, form);
            let node = self.tree.add(parent, NodeKind::Unread, start);
            self.end(node);
        }
    }

    /// The `Skipped` node starts at the text's first code. Text with no code in it gets no node.
    fn skip(&mut self, parent: NodeId, ends: impl FnMut(&Token) -> bool) {
        let from = self.next_token_index;
        self.take_text(ends);
        let start = self.find(from, is_code);
        if start < self.next_token_index {
            let node = self.tree.add(parent, NodeKind::Skipped, start);
            self.end(node);
        }
    }

    /// Takes text that isn't read, and the lines below it that go on from it.
    /// Text that ends at once is no text, so nothing goes on from it.
    fn take_text(&mut self, mut ends: impl FnMut(&Token) -> bool) {
        let goes_on = |token: &Token| {
            token.text == "else" || token.kind == TokenKind::Colon || goes_on_from_value(token)
        };
        loop {
            let start = self.next_token_index;
            self.take_until(&mut ends);
            if start == self.next_token_index || !self.take_to_code(goes_on) {
                return;
            }
        }
    }

    /// The node holds the next token alone.
    fn leaf(&mut self, parent: NodeId, kind: NodeKind) {
        let node = self.tree.add(parent, kind, self.next_token_index);
        self.advance();
        self.end(node);
    }

    /// Only inside a function. The node ends at `code_end`.
    fn end(&mut self, node: NodeId) {
        self.tree.end(node, self.code_end());
    }

    /// The index after the last token taken that isn't a space, a line break or a comment.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token's index is below the length of the token list, so one more fits in `usize`"
    )]
    fn code_end(&self) -> usize {
        let mut taken = self.tree.tokens.iter().take(self.next_token_index);
        taken.rposition(is_code).map_or(0, |last| last + 1)
    }

    /// `None` at the end of the text to read.
    fn next_token(&self) -> Option<&Token> {
        let token = self.tree.tokens.get(self.next_token_index);
        token.filter(|_| self.place != Place::CutOff)
    }

    /// `None` at the end of the text to read.
    fn peek(&self) -> Option<TokenKind> {
        self.next_token().map(|token| token.kind)
    }

    /// The next token's text, when it is a name or a reserved word.
    fn next_word(&self) -> Option<&str> {
        self.next_token()
            .filter(|token| matches!(token.kind, TokenKind::Name | TokenKind::Reserved))
            .map(|token| token.text.as_str())
    }

    /// Each reader of a value asks this first, since the word is that name wherever a value goes.
    fn is_reserved_name(&self) -> bool {
        self.next_token()
            .is_some_and(|token| self.reserved_names.contains(&token.text))
    }

    /// Takes the spaces, line breaks and comments before the next code, on this line or below it, when that code is `wanted`. Returns whether it is.
    /// The code may be the first word of a declaration line, which is past the text to read.
    fn take_to_code(&mut self, wanted: impl FnOnce(&Token) -> bool) -> bool {
        let index = self.find(self.next_token_index, is_code);
        let found = self.tree.tokens.get(index).is_some_and(wanted);
        if found {
            self.take_until(is_code);
        }
        found
    }

    /// Takes the next token, which the caller has seen. Code that reads a function takes tokens only here.
    /// After a line break in a function it asks about the next line. A declaration line there ends the text to read at its first word.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token follows, so one more is at most the length of the token list"
    )]
    fn advance(&mut self) {
        let line_break = self.peek() == Some(TokenKind::Newline);
        self.next_token_index += 1;
        if line_break
            && self.place == Place::Function
            && matches!(self.line().kind, LineKind::Code(Start::DeclarationLine))
        {
            self.next_token_index = self.find(self.next_token_index, |token| {
                token.kind != TokenKind::Space
            });
            self.place = Place::CutOff;
        }
    }

    fn take(&mut self, kind: TokenKind) -> bool {
        let found = self.peek() == Some(kind);
        if found {
            self.advance();
        }
        found
    }

    /// Asks `ends` once for each token, in order, so `ends` may count.
    fn take_until(&mut self, mut ends: impl FnMut(&Token) -> bool) {
        while self.next_token().is_some_and(|token| !ends(token)) {
            self.advance();
        }
    }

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

    fn expected(&mut self, what: &str) -> Unexpected {
        self.expected_at(self.next_token_index, what, self.peek());
        Unexpected
    }

    /// A `kind` of `None` means the end of the text to read.
    fn expected_at(&mut self, index: usize, what: &str, kind: Option<TokenKind>) {
        let found = match kind {
            Some(kind) => kind_name(kind),
            None if self.place == Place::CutOff => "a declaration line",
            None => "the end of the file",
        };
        let reason = format!("Expected {what}, found {found}.");
        self.report(index, Code::Syntax, reason);
    }

    fn report_unread(&mut self, index: usize, form: &str) {
        let reason = format!("`fam` doesn't read {form} yet.");
        self.report(index, Code::Syntax, reason);
    }

    /// With no token at `index`, the problem is at the end of the file.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "an offset in a source held in memory is below `usize::MAX`"
    )]
    fn report(&mut self, index: usize, code: Code, reason: String) {
        let tokens = &self.tree.tokens;
        let offset = match tokens.get(index) {
            Some(token) => token.byte_offset,
            None => tokens
                .last()
                .map_or(0, |last| last.byte_offset + last.text.len()),
        };
        let location = Location::at(self.path, self.lines, offset);
        self.problems.push(Problem::new(code, location, reason));
    }
}

/// A run of lines that aren't declarations ends at any line that starts one, and a declaration at the next declaration line.
fn stays_in(kind: NodeKind, start: Start) -> bool {
    if kind == NodeKind::Skipped {
        start == Start::None
    } else {
        start != Start::DeclarationLine
    }
}

fn not_a_declaration_reason() -> String {
    format!(
        "A top-level line starts a declaration: {}.",
        listed(&DECLARATION_KEYWORDS, "or")
    )
}

fn starts_header_line(token: &Token) -> bool {
    HEADER_WORDS.contains(&token.text.as_str())
}

/// Whether `token` starts text that `fam` doesn't read yet, where a value starts or after one: a `(` or an operator, which a `.` and a `[` count as, or a `with` after a value.
/// `GOES_ON_AFTER` also holds a `,` and a `:`, which have kinds of their own and are neither.
fn starts_unread(token: &Token) -> bool {
    let text = token.text.as_str();
    match token.kind {
        TokenKind::OpenParen => true,
        TokenKind::Name => text == "with",
        TokenKind::Unknown => matches!(text, "." | "[") || GOES_ON_AFTER.contains(&text),
        _ => false,
    }
}

/// Whether a line that starts with `token` goes on from the value above it.
fn goes_on_from_value(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Unknown | TokenKind::TripleEquals)
}

/// A line break or a comment.
fn ends_line(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Newline | TokenKind::Comment)
}

/// What opens a function's body in text that isn't read: a `{`, unless it is right after an open bracket or an operator, where it starts a value or a type.
/// `may_open` says whether a `{` can open it before any other code.
fn opens_body(mut may_open: bool) -> impl FnMut(&Token) -> bool {
    move |token| {
        let opens = may_open && token.kind == TokenKind::OpenBrace;
        if is_code(token) {
            may_open = match token.text.as_str() {
                "(" | "[" => false,
                // Either may end a type, and the `>` of an `=>` comes after its `=`.
                ">" | "?" => may_open,
                text => !GOES_ON_AFTER.contains(&text),
            };
        }
        opens
    }
}

/// What ends the text of a parameter's type: the `,` or `)` after the parameter, the `{` of the body, or an `->` that isn't right after a `)`.
/// One right after a `)` is a function type's own. Its own blocks are taken whole.
fn type_end() -> impl FnMut(&Token) -> bool {
    // What closes each `(`, `[` and `<` that is open, the innermost last.
    let mut closing = Vec::new();
    let mut after_parentheses = false;
    let mut opens_body = opens_body(true);
    outside_braces(move |token| {
        if opens_body(token) {
            return true;
        }
        match token.text.as_str() {
            "->" if !after_parentheses => return true,
            "," | ")" if closing.is_empty() => return true,
            "(" => closing.push(")"),
            "[" => closing.push("]"),
            "<" => closing.push(">"),
            text => {
                closing.pop_if(|innermost| *innermost == text);
            }
        }
        if is_code(token) {
            after_parentheses = token.kind == TokenKind::CloseParen;
        }
        false
    })
}

/// What ends a statement: a `}` it didn't open, or the end of a line it doesn't go on over. Its own blocks are taken whole.
fn statement_end() -> impl FnMut(&Token) -> bool {
    outside_braces(text_end(TokenKind::CloseBrace, &GOES_ON_AFTER))
}

/// What ends text that may go on over several lines: a token of kind `closing`, or the end of a line.
/// The text goes on over a line's end while a `(` or `[` is open, or when its last code is one of `goes_on_after`.
/// It doesn't ask about the line below, which `Parser::take_text` does.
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
        TokenKind::Reserved => "a reserved word",
        TokenKind::Int => "a number",
        TokenKind::String => "a string",
        TokenKind::UnclosedString => "an unclosed string",
        TokenKind::OpenParen => "`(`",
        TokenKind::CloseParen => "`)`",
        TokenKind::OpenBrace => "`{`",
        TokenKind::CloseBrace => "`}`",
        TokenKind::Arrow => "`->`",
        TokenKind::Colon => "`:`",
        TokenKind::Comma => "`,`",
        TokenKind::Semicolon => "`;`",
        TokenKind::SingleQuoted => "a single-quoted string",
        TokenKind::BlockComment => "a block comment",
        TokenKind::TripleEquals => "`===`",
        TokenKind::ByteOrderMark => "a byte order mark",
        TokenKind::Unknown => "an unknown character",
    }
}
