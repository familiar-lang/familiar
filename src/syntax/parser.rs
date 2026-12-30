use super::lexer::{Token, TokenKind};
use super::{
    DECLARATION_KEYWORDS, NodeId, NodeKind, Start, Tree, declaration_start, is_code, join,
    string_value,
};
use crate::problems::{Code, LineStarts, Location, Problem, listed};

#[cfg(test)]
mod tests;

const HEADER_WORDS: [&str; 4] = ["uses", "fails", "requires", "ensures"];

/// The first release's header words that no function has. A later one, such as `limit`, is a likely name too, so it isn't here.
const OTHER_HEADER_WORDS: [&str; 5] = ["audit", "where", "access", "caller", "gives"];

const TEST_LINE_WORDS: [&str; 3] = ["let", "given", "expect"];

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
        code_end: 0,
        place: Place::TopLevel,
        reserved_names: Vec::new(),
    };
    parser.file();
    (parser.tree, parser.problems)
}

/// Steps back only at the end of `declaration`.
struct Parser<'a> {
    path: &'a str,
    lines: &'a LineStarts,
    tree: Tree,
    problems: Vec<Problem>,
    /// At the end of the file, the number of tokens. The token at it is a space only at the start of a line.
    next_token_index: usize,
    /// The index after the last token of code that `advance` took.
    code_end: usize,
    place: Place,
    /// The reserved words that are names in scope in the declaration being read. One in the skipped text of a function's first lines counts too, since it may be a name. Each is there once, in the order given.
    reserved_names: Vec<String>,
}

/// Says what a declaration line does where the parser is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Place {
    /// `file` asks about each line itself.
    TopLevel,
    /// The next declaration line ends the declaration.
    Declaration,
    /// At the first word of the next declaration line. The text to read ends there, as it does at the end of the file.
    CutOff,
}

/// A block of an `if` whose `}` is still to come.
struct OpenBlock {
    /// The `If` it is in.
    parent: NodeId,
    node: NodeId,
    /// How many of `Parser::reserved_names` are from above it.
    names_above: usize,
}

/// A problem that says what was expected is reported at the next token, and the text from there can't be read.
struct Unexpected;

/// An expression breaks off, and the problem is reported.
struct BreaksOff {
    /// The node that the text from the next token on goes into. With `None` that text is skipped.
    unread: Option<NodeId>,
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
    fn file(&mut self) {
        self.take(TokenKind::ByteOrderMark);
        // The first token of the comment lines right above the current line, with no blank line between.
        let mut comments = None;
        while self.peek().is_some() {
            let first = self.next_token_index;
            match self.line_kind() {
                LineKind::Blank => comments = None,
                LineKind::Comment => {
                    comments.get_or_insert(first);
                }
                LineKind::Code(start) => {
                    let above = comments.take();
                    self.take(TokenKind::Space);
                    if start == Start::None {
                        self.not_a_declaration(first);
                    } else {
                        self.declaration(above.unwrap_or(first));
                    }
                }
            }
            self.next_token_index = self.line_end(self.next_token_index);
            self.take(TokenKind::Newline);
        }
    }

    /// The line starts at the token `start`, and the next token is its first code. The line goes into the run above it, or starts one. A run is one problem.
    fn not_a_declaration(&mut self, start: usize) {
        let root = self.tree.root();
        let run = match self.tree.children(root).last() {
            Some(&last) if self.tree.kind(last) == NodeKind::Skipped => last,
            _ => {
                let keywords = listed(&DECLARATION_KEYWORDS, "or");
                let reason = format!("A top-level line starts a declaration: {keywords}.");
                self.report(self.next_token_index, Code::NotADeclaration, reason);
                self.tree.add(root, NodeKind::Skipped, start)
            }
        };
        self.tree.end(run, self.line_end(start));
    }

    /// The line starts at the next token. A block comment that spans line breaks belongs to the line it starts on.
    fn line_kind(&self) -> LineKind {
        let rest = self.tree.tokens.iter().skip(self.next_token_index);
        let line = rest.take_while(|token| token.kind != TokenKind::Newline);
        let mut kinds = line.clone().map(|token| token.kind);
        match kinds.find(|&kind| kind != TokenKind::Space) {
            None => LineKind::Blank,
            Some(TokenKind::Comment) => LineKind::Comment,
            Some(_) => LineKind::Code(declaration_start(&join(line))),
        }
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
    /// The reader of its kind adds the node and returns it. It takes all of the declaration's text, also when that breaks off: code it leaves on the line is a problem of its own, and the lines below are read as top-level lines.
    /// Leaves the parser at the end of the declaration's last line with code, so `file` reads the comments and the declaration line below it.
    fn declaration(&mut self, start: usize) {
        self.place = Place::Declaration;
        self.reserved_names.clear();
        if self.next_word() == Some("private") {
            let private = self.next_token_index;
            self.advance();
            if self.next_word() == Some("test") {
                self.report(private, Code::Syntax, "A test is never `private`.");
            }
        }
        let node = match self.next_word() {
            Some("function") => self.function(start),
            Some("test") => self.test(start),
            _ => self.unread_declaration(start),
        };
        if self.require_end(ends_line).is_err() {
            // Not `skip`: the declaration ends with this line, so the line below is a top-level line.
            let skipped = self.start(node, NodeKind::Skipped);
            self.take_until(ends_line);
            self.end(skipped);
        }
        self.next_token_index = self.line_end(self.code_end);
        self.place = Place::TopLevel;
        self.tree.end(node, self.next_token_index);
    }

    /// The next token is the keyword or `export`.
    fn unread_declaration(&mut self, start: usize) -> NodeId {
        let form = match self.next_word() {
            Some("export") | None => "`export`".to_owned(),
            Some(keyword) => format!("`{keyword}` declarations"),
        };
        self.report_unread(self.next_token_index, &form);
        self.take_until(|_| false);
        self.tree.add(self.tree.root(), NodeKind::Unread, start)
    }

    /// The next token is the keyword.
    fn function(&mut self, start: usize) -> NodeId {
        let node = self.tree.add(self.tree.root(), NodeKind::Function, start);
        self.advance();
        if self.signature(node).is_err() {
            // The token found is never the body's `{`, so a `{` found is skipped with its block.
            let found_brace = self.peek() == Some(TokenKind::OpenBrace);
            let from = self.next_token_index;
            self.skip(node, outside_braces(opens_body(!found_brace)));
            // The text skipped may hold parameters, so each reserved word in it may be a name.
            let taken = self.tree.tokens.iter().take(self.next_token_index);
            let words: Vec<_> = taken
                .skip(from)
                .filter(|token| token.kind == TokenKind::Reserved)
                .map(|token| token.text.clone())
                .collect();
            self.add_reserved_names(words);
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            self.body(node);
        }
        node
    }

    /// Reads from the function's name up to the `{` of its body.
    fn signature(&mut self, function: NodeId) -> Result<(), Unexpected> {
        self.name("the function's name", &[TokenKind::OpenParen], false)?;
        self.parameters(function)?;
        if self.peek() == Some(TokenKind::Arrow) {
            self.return_type(function)?;
        } else if self.next_token().is_some_and(|token| {
            !ends_line(token) && !starts_header_line(token) && token.kind != TokenKind::OpenBrace
        }) {
            return Err(self.expected("`->` and a type, or `{`"));
        }
        self.header_lines(function)
    }

    /// The next token is the keyword.
    fn test(&mut self, start: usize) -> NodeId {
        let node = self.tree.add(self.tree.root(), NodeKind::Test, start);
        self.advance();
        let name = self.test_name();
        if name.and_then(|()| self.header_lines(node)).is_err() {
            // When the `{` of the body is what is missing, the text skipped is the body, and may hold blocks of its own.
            self.skip(node, expressions_end(|_| false));
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            self.body(node);
        }
        node
    }

    /// Takes a test's name, and reports each `\` in it that starts no escape.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "an offset in a source held in memory is below `usize::MAX`"
    )]
    fn test_name(&mut self) -> Result<(), Unexpected> {
        let index = self.next_token_index;
        self.require(TokenKind::String, "the test's name in double quotes")?;
        if let Some(name) = self.tree.tokens.get(index)
            && let Err(unknown) = string_value(&name.text)
        {
            let start = name.byte_offset;
            let reason = r#"In a test's name a `\` stands only before a `"` or another `\`. Take it out, or write `\\` for a `\`."#;
            for offset in unknown {
                self.report_at(start + offset, Code::UnknownEscape, reason);
            }
        }
        Ok(())
    }

    /// Reads from the end of a declaration's first line up to the `{` of its body. Only the first header line gives a problem, since the lines under it aren't read.
    fn header_lines(&mut self, declaration: NodeId) -> Result<(), Unexpected> {
        self.take_until(is_code);
        if self.next_token().is_some_and(starts_header_line) {
            let is_test = self.tree.kind(declaration) == NodeKind::Test;
            let start = self.next_token_index;
            match self.next_word() {
                Some(word) if is_test => {
                    let reason = format!("A test has no `{word}` line.");
                    self.report(start, Code::HeaderLine, reason);
                }
                Some(word) if OTHER_HEADER_WORDS.contains(&word) => {
                    let own = listed(&HEADER_WORDS, "and");
                    let reason =
                        format!("A function has no `{word}` line. Its header lines are {own}.");
                    self.report(start, Code::HeaderLine, reason);
                }
                _ => self.report_unread(start, "header lines"),
            }
            let node = self.start(declaration, NodeKind::Unread);
            self.take_until(header_lines_end());
            self.end(node);
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            Ok(())
        } else {
            Err(self.expected("`{`"))
        }
    }

    /// Takes the name a declaration, a parameter or a local gives. With `may_be_below`, what follows the name may stand on a line below, and the line breaks and comments before it are taken too.
    /// A reserved word is taken and returned, and is a problem when one of `followed_by` comes next. When something else does, the caller finds that and reports it.
    fn name(
        &mut self,
        what: &str,
        followed_by: &[TokenKind],
        may_be_below: bool,
    ) -> Result<Option<String>, Unexpected> {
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
        if may_be_below {
            self.take_until(is_code);
        }
        if let Some(word) = &reserved
            && self.peek().is_some_and(|next| followed_by.contains(&next))
        {
            let reason =
                format!("`{word}` is a reserved word, so nothing can have it as its name.");
            self.report(index, Code::ReservedWord, reason);
        }
        Ok(reserved)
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
            self.report_comment(start, "a comment beside parameters");
        }
        closed
    }

    /// Reports the first comment from the token at `start` to the last code taken, if there is one.
    fn report_comment(&mut self, start: usize, form: &str) {
        let tokens = self.tree.tokens.iter().enumerate();
        let mut taken = tokens.take(self.code_end).skip(start);
        if let Some((index, _)) = taken.find(|(_, token)| token.kind == TokenKind::Comment) {
            self.report_unread(index, form);
        }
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
        let reserved = self.name("a parameter's name", &[TokenKind::Colon], true)?;
        self.add_reserved_names(reserved);
        let node = self.tree.add(parameters, NodeKind::Parameter, start);
        let read = self.parameter_type(node);
        self.end(node);
        read
    }

    /// Leaves the parser at the code after the type and any default value.
    fn parameter_type(&mut self, parameter: NodeId) -> Result<(), Unexpected> {
        self.require(TokenKind::Colon, "`:` and the parameter's type")?;
        self.take_until(is_code);
        if !self.type_start() {
            return Err(self.expected("a type name"));
        }
        self.take_until(is_code);
        match self.peek() {
            Some(TokenKind::Equals) => {
                let reason = "A parameter has no default value. Pass the value at each call.";
                self.report(self.next_token_index, Code::Syntax, reason);
                self.skip(parameter, type_end());
            }
            Some(
                TokenKind::OpenParen
                | TokenKind::Unknown
                | TokenKind::Comparison
                | TokenKind::FatArrow,
            ) => self.unread(
                self.next_token_index,
                parameter,
                "this parameter",
                type_end(),
            ),
            _ => {}
        }
        Ok(())
    }

    /// Takes the name a type starts with, and leaves a `(` to the caller. Returns whether a type starts here.
    fn type_start(&mut self) -> bool {
        self.take(TokenKind::Name) || self.peek() == Some(TokenKind::OpenParen)
    }

    /// The next token is the `->`.
    fn return_type(&mut self, function: NodeId) -> Result<(), Unexpected> {
        let node = self.start(function, NodeKind::ReturnType);
        self.advance();
        if !self.type_start() {
            self.end(node);
            return Err(self.expected("a type name after `->`"));
        }
        let after_name = self.next_token_index;
        self.take_to_code(|token| token.text == "|");
        let ends = text_end(TokenKind::OpenBrace, |_| false, 0);
        self.unread(after_name, node, "this return type", ends);
        self.end(node);
        Ok(())
    }

    /// The next token is the `{`. A body with no `}` runs to the end of the text to read, and so does each block open there.
    fn body(&mut self, declaration: NodeId) {
        let is_test = self.tree.kind(declaration) == NodeKind::Test;
        let open = self.next_token_index;
        let body = self.start(declaration, NodeKind::Body);
        self.advance();
        // The innermost last.
        let mut blocks: Vec<OpenBlock> = Vec::new();
        loop {
            self.take_until(is_code);
            let innermost = blocks.last().map_or(body, |block| block.node);
            if self.peek().is_none() {
                if !self.string_may_hold_brace(innermost) {
                    self.expected_at(open, "`}` to close the body", None);
                }
                break;
            }
            if self.take(TokenKind::CloseBrace) {
                let Some(block) = blocks.pop() else {
                    break;
                };
                self.end_block(&block);
                blocks.extend(self.after_block(&block));
            } else if is_test {
                self.test_line(body);
            } else {
                blocks.extend(self.statement(innermost));
            }
        }
        for block in &blocks {
            self.end_block(block);
        }
        self.end(body);
    }

    /// Whether the last statement in `block`, a body too, is one that is read and ends in an unclosed string, which may have taken the `}`.
    fn string_may_hold_brace(&self, block: NodeId) -> bool {
        let statement = self.tree.children(block).last();
        let is_read = statement
            .is_some_and(|&id| !matches!(self.tree.kind(id), NodeKind::Unread | NodeKind::Skipped));
        let last = self.tree.tokens.iter().take(self.code_end).next_back();
        is_read && last.is_some_and(|token| token.kind == TokenKind::UnclosedString)
    }

    /// The next token is the `if`. Reads the condition after it, and opens its block. With no `{` there is none, and the `if` ends.
    fn condition(&mut self, parent: NodeId) -> Option<OpenBlock> {
        self.advance();
        if self.expression(parent, condition_end) && !self.take_to_code(is_open_brace) {
            self.expected("`{`");
            self.take_to_code(goes_on_from_value);
            self.rest_of_value(parent, condition_end(0));
        }
        let block = self.open_block(parent, NodeKind::Block);
        self.end(parent);
        block
    }

    /// Opens a block when the next code, on this line or below it, is a `{`.
    fn open_block(&mut self, parent: NodeId, kind: NodeKind) -> Option<OpenBlock> {
        if !self.take_to_code(is_open_brace) {
            return None;
        }
        let node = self.start(parent, kind);
        self.advance();
        Some(OpenBlock {
            parent,
            node,
            names_above: self.reserved_names.len(),
        })
    }

    /// Its `if` ends with it, until more of the `if` is read.
    fn end_block(&mut self, block: &OpenBlock) {
        self.end(block.node);
        self.end(block.parent);
        self.reserved_names.truncate(block.names_above);
    }

    /// Reads the `else` after `block`, when it may have one, and opens the next block. Any other text up to the end of the statement is skipped, also after an `else`, and the `if` ends.
    fn after_block(&mut self, block: &OpenBlock) -> Option<OpenBlock> {
        let parent = block.parent;
        let is_last = self.tree.kind(block.node) == NodeKind::Else;
        if !is_last && self.take_to_code(|token| token.text == "else") {
            self.advance();
            if self.next_word() == Some("if") {
                return self.condition(parent);
            }
            let last = self.open_block(parent, NodeKind::Else);
            if last.is_some() {
                return last;
            }
            self.expected("`{`");
        } else if self.require_end(statement_end(0)).is_ok() {
            return None;
        }
        self.skip(parent, statement_end(0));
        self.end(parent);
        None
    }

    /// Returns the block it opens, when it is an `if`.
    fn statement(&mut self, parent: NodeId) -> Option<OpenBlock> {
        let start = self.next_token_index;
        match self.next_word() {
            Some("if") => {
                let node = self.start(parent, NodeKind::If);
                return self.condition(node);
            }
            Some("return") => self.return_statement(parent),
            Some("let") => self.let_statement(parent),
            Some(_) if self.gives_new_value() => self.reassignment(parent),
            Some("else" | "in" | "true" | "false" | "none") | None => {
                self.expected("a statement");
                self.skip(parent, statement_end(0));
            }
            Some(_) => self.unread(start, parent, "this statement", statement_end(0)),
        }
        None
    }

    fn test_line(&mut self, body: NodeId) {
        let start = self.next_token_index;
        match self.next_word() {
            Some("let") => self.let_statement(body),
            Some("expect") => self.expect_line(body),
            Some("given") => self.unread(start, body, "`given` lines", test_line_end()),
            _ => {
                let words = listed(&TEST_LINE_WORDS, "and");
                let reason = format!("A test holds {words} lines, and nothing else.");
                self.report(start, Code::Syntax, reason);
                self.skip(body, test_line_end());
            }
        }
    }

    /// The next token is the `expect`.
    fn expect_line(&mut self, body: NodeId) {
        let node = self.start(body, NodeKind::Expect);
        self.advance();
        if let Some(tests) = self.other_test() {
            self.unread(self.next_token_index, node, tests, test_line_end());
        } else if self.expression(node, |_| test_line_end())
            && (self.expect_goes_on() || self.value_goes_on("a line of the test"))
        {
            self.rest_of_value(node, test_line_end());
        }
        self.end(node);
    }

    /// The kind of test that starts at the next token, right after an `expect`, when `fam` doesn't read that kind yet.
    fn other_test(&self) -> Option<&'static str> {
        match (self.next_word()?, self.after_next()?.kind) {
            (
                "GET" | "HEAD" | "POST" | "PUT" | "PATCH" | "DELETE" | "QUERY" | "OPTIONS",
                TokenKind::String,
            ) => Some("route tests"),
            ("tool", TokenKind::Name) => Some("tool tests"),
            ("run", TokenKind::Name) => Some("run tests"),
            _ => None,
        }
    }

    /// Whether one of the words that go on from the value of an `expect` comes after the value just read: each of them as the next token, and `fails` and `within` as the next code too. Goes to it and reports it, since `fam` reads none of them yet.
    fn expect_goes_on(&mut self) -> bool {
        self.take_to_code(|token| matches!(token.text.as_str(), "fails" | "within"));
        let Some(word @ ("fails" | "succeeds" | "called" | "not" | "within")) = self.next_word()
        else {
            return false;
        };
        let form = format!("`{word}` after an `expect`");
        self.report_unread(self.next_token_index, &form);
        true
    }

    /// Whether the next token is a name with a `=` after it on its line.
    fn gives_new_value(&self) -> bool {
        let after = self.after_next().map(|token| token.kind);
        self.peek() == Some(TokenKind::Name) && after == Some(TokenKind::Equals)
    }

    /// The next token is the `return`.
    fn return_statement(&mut self, parent: NodeId) {
        let node = self.start(parent, NodeKind::Return);
        self.advance();
        if !self.next_token().is_none_or(statement_end(0)) {
            self.last_expression(node);
        }
        self.end(node);
    }

    /// The next token is the `let`. When it breaks off before its `=`, all of it is skipped.
    fn let_statement(&mut self, parent: NodeId) {
        if self.after_next().is_some_and(|token| token.text == "_") {
            self.unread(self.next_token_index, parent, "`let _`", statement_end(0));
            return;
        }
        let node = self.start(parent, NodeKind::Let);
        self.advance();
        if self.local(node).is_err() {
            self.tree.set_kind(node, NodeKind::Skipped);
            // It may break off at the end of its line, and the line below may go on from it.
            self.take_to_code(goes_on_from_unread);
            self.take_text(statement_end(0));
        }
        self.end(node);
    }

    /// Reads from the local's name to the end of its `let`.
    fn local(&mut self, node: NodeId) -> Result<(), Unexpected> {
        let reserved = self.name(
            "the local's name",
            &[TokenKind::Equals, TokenKind::Colon],
            false,
        )?;
        match self.peek() {
            Some(TokenKind::Equals) => self.value_after_equals(node),
            Some(TokenKind::Colon) => self.unread(
                self.next_token_index,
                node,
                "a `let` with a type",
                statement_end(0),
            ),
            _ => return Err(self.expected("`=` and a value")),
        }
        // The local isn't in scope in its own value, where the word is what it was.
        self.add_reserved_names(reserved);
        Ok(())
    }

    /// The next token is the name.
    fn reassignment(&mut self, parent: NodeId) {
        let node = self.start(parent, NodeKind::Reassignment);
        self.advance();
        self.value_after_equals(node);
        self.end(node);
    }

    /// The next token is the `=`. The value is the next code, on its line or below it.
    fn value_after_equals(&mut self, parent: NodeId) {
        self.advance();
        self.take_until(is_code);
        self.last_expression(parent);
    }

    /// Reads the expression a statement ends with, to the end of the statement.
    fn last_expression(&mut self, parent: NodeId) {
        if self.expression(parent, statement_end) && self.value_goes_on("a statement") {
            self.rest_of_value(parent, statement_end(0));
        }
    }

    /// Whether text goes on from the value just read, on its line or below it. Goes to it and reports it. `below` is what was expected on the line below.
    fn value_goes_on(&mut self, below: &str) -> bool {
        if self.require_end(statement_end(0)).is_err() {
            return true;
        }
        let goes_on = self.take_to_code(goes_on_from_value);
        if goes_on {
            self.expected(below);
        }
        goes_on
    }

    /// Reads one expression into a node, `parent`'s last child, and reports what is wrong with it. A comment between the code before it and its first token counts as one inside it.
    /// Returns whether all of it is read. When it isn't, the text is taken up to what `ends` gives for the number of brackets that are open.
    fn expression<E: FnMut(&Token) -> bool>(
        &mut self,
        parent: NodeId,
        ends: fn(usize) -> E,
    ) -> bool {
        let start = self.code_end;
        let mut open = Vec::new();
        let read = self.values(parent, &mut open);
        self.report_comment(start, "a comment inside an expression");
        let Err(BreaksOff { unread }) = read else {
            let goes_on = self.unread_operator();
            if goes_on {
                self.rest_of_value(parent, ends(0));
            }
            return !goes_on;
        };
        let calls = open
            .iter()
            .filter(|&&id| self.tree.kind(id) == NodeKind::Call);
        let ends = ends(calls.count());
        if let Some(node) = unread {
            self.take_text(ends);
            self.end(node);
        } else {
            self.skip(open.last().copied().unwrap_or(parent), ends);
        }
        for node in open {
            self.tree.set_kind(node, NodeKind::Incomplete);
            self.end(node);
        }
        false
    }

    /// Reads a value, or a call or a comparison with all that is in it. `open` holds the calls and the comparisons that haven't ended, the innermost last.
    fn values(&mut self, parent: NodeId, open: &mut Vec<NodeId>) -> Result<(), BreaksOff> {
        loop {
            let holder = open.last().copied().unwrap_or(parent);
            let kind = self.value_kind(self.tree.kind(holder) == NodeKind::Call);
            if kind == NodeKind::Call {
                open.push(self.call(holder));
                // Right after the `(`, a `)` ends a call that passes nothing.
                if self.peek() != Some(TokenKind::CloseParen) {
                    continue;
                }
            } else {
                self.value(holder, kind)?;
            }
            // A `)` ends a call, which is a value too.
            while !self.comparison(parent, open) {
                let Some(&call) = open.last() else {
                    return Ok(());
                };
                if self.comma() {
                    break;
                }
                if !self.take(TokenKind::CloseParen) {
                    return Err(self.rest_of_argument(call));
                }
                self.end(call);
                open.pop();
            }
        }
    }

    /// Ends the comparison whose second value was just read. In a call, takes all that stands before the next code.
    /// When the value ended no comparison, takes a comparison operator after it, or outside a call a `=`, up to the next code. Returns whether a second value has to follow.
    fn comparison(&mut self, parent: NodeId, open: &mut Vec<NodeId>) -> bool {
        let ended = open.pop_if(|id| self.tree.kind(*id) == NodeKind::Comparison);
        if let Some(comparison) = ended {
            self.end(comparison);
        }
        if !open.is_empty() {
            self.take_until(is_code);
        }
        match self.peek() {
            _ if ended.is_some() => return false,
            Some(TokenKind::Comparison) => {}
            // In a call, a `=` is likely meant to name an argument.
            Some(TokenKind::Equals) if open.is_empty() => {
                self.expected("`==`");
            }
            _ => return false,
        }
        let holder = open.last().copied().unwrap_or(parent);
        open.push(self.tree.wrap_last(holder, NodeKind::Comparison));
        self.advance();
        self.take_until(is_code);
        true
    }

    /// What the next token starts where a value goes: a value or a call, `Unread` for a form that isn't read, or `Skipped` when it starts none.
    fn value_kind(&self, is_argument: bool) -> NodeKind {
        let Some(first) = self.next_token() else {
            return NodeKind::Skipped;
        };
        let mut after = self.tree.tokens.iter().skip(self.next_token_index).skip(1);
        // What is right after it, such as the exponent of `1e-9`, the `.` of `a.b` or the rest of a `"""`.
        let second = after.clone().next().map_or("", |token| &token.text);
        let next_code = after.find(|token| is_code(token)).map(|token| token.kind);
        let after_next = self.after_next().map(|token| token.kind);
        match (first.kind, first.text.as_str()) {
            _ if self.is_reserved_name() => NodeKind::Incomplete,
            (TokenKind::UnclosedString, _) => NodeKind::Incomplete,
            (TokenKind::String, "\"\"") if second.starts_with('"') => NodeKind::Unread,
            (TokenKind::String, _) => NodeKind::String,
            (TokenKind::Int, _) if second.starts_with(['e', 'E']) => NodeKind::Unread,
            (TokenKind::Int, _) => NodeKind::Int,
            (TokenKind::Reserved, "true" | "false") => NodeKind::Bool,
            (TokenKind::Reserved, "match" | "try" | "none") => NodeKind::Unread,
            (TokenKind::Name, _) if second == "." => NodeKind::Unread,
            // The name of an argument.
            (TokenKind::Name, _) if is_argument && next_code == Some(TokenKind::Colon) => {
                NodeKind::Unread
            }
            (TokenKind::Name, _) if after_next == Some(TokenKind::OpenParen) => NodeKind::Call,
            (TokenKind::Name, _) => NodeKind::Name,
            (TokenKind::OpenParen | TokenKind::Unknown, _) if starts_unread(first) => {
                NodeKind::Unread
            }
            _ => NodeKind::Skipped,
        }
    }

    /// The token after the next one, past any spaces between the two. It may be a line break.
    fn after_next(&self) -> Option<&Token> {
        let mut after = self.tree.tokens.iter().skip(self.next_token_index).skip(1);
        after.find(|token| token.kind != TokenKind::Space)
    }

    /// Takes a call's name and its `(`, and leaves the parser at the code after them.
    fn call(&mut self, parent: NodeId) -> NodeId {
        let node = self.start(parent, NodeKind::Call);
        self.advance();
        self.take(TokenKind::OpenParen);
        self.take_until(is_code);
        node
    }

    /// Reads the value at the next token into a node, `parent`'s last child. `kind` is its `value_kind`.
    fn value(&mut self, parent: NodeId, kind: NodeKind) -> Result<(), BreaksOff> {
        let index = self.next_token_index;
        let unread = match kind {
            NodeKind::Unread => {
                self.report_unread(index, "this expression");
                Some(self.start(parent, kind))
            }
            NodeKind::Skipped => {
                self.expected("a value");
                None
            }
            _ if self.peek() == Some(TokenKind::UnclosedString) => {
                let line_end = Some(TokenKind::Newline);
                self.expected_at(index, "the string's closing quote", line_end);
                self.leaf(parent, kind);
                None
            }
            _ => {
                self.leaf(parent, kind);
                return Ok(());
            }
        };
        Err(BreaksOff { unread })
    }

    /// The next token can't follow an argument, `call`'s last child.
    fn rest_of_argument(&mut self, call: NodeId) -> BreaksOff {
        let is_unread = self.unread_operator();
        if !is_unread {
            self.expected("`,` or `)`");
        }
        let next = self.next_token();
        let goes_on = if self.tree.code_before(self.next_token_index).is_some() {
            next.is_some_and(|token| token.kind != TokenKind::CloseBrace)
        } else {
            // Any other text below the argument is most likely the next statement.
            is_unread || next.is_some_and(goes_on_from_value)
        };
        let unread = goes_on.then(|| self.tree.wrap_last(call, NodeKind::Unread));
        // The missing `)` may go anywhere in the last argument, so no call and no comparison there can be judged. An argument in an `Unread` node stays as it is, since nothing in one is judged.
        let mut nodes = Vec::from_iter(self.tree.children(call).last().copied());
        while let Some(node) = nodes.pop() {
            if matches!(self.tree.kind(node), NodeKind::Call | NodeKind::Comparison) {
                self.tree.set_kind(node, NodeKind::Incomplete);
                nodes.extend(self.tree.children(node));
            }
        }
        BreaksOff { unread }
    }

    /// Whether an operator that isn't read goes on from the value just read: any at the next token, or a `.` or `?.` as the next code. Goes to it and reports it.
    fn unread_operator(&mut self) -> bool {
        let next_code = self.find(self.next_token_index, is_code);
        let start = join(self.tree.tokens.iter().skip(next_code).take(2));
        let found = self.next_token().is_some_and(starts_unread)
            || start.starts_with('.')
            || start.starts_with("?.");
        if found {
            self.take_until(is_code);
            self.report_unread(self.next_token_index, "this expression");
        }
        found
    }

    /// The text goes into one `Unread` node with the value it goes on from, `parent`'s last child. Text that ends at once gives nothing.
    fn rest_of_value(&mut self, parent: NodeId, ends: impl FnMut(&Token) -> bool) {
        let start = self.next_token_index;
        self.take_text(ends);
        if start < self.next_token_index {
            let node = self.tree.wrap_last(parent, NodeKind::Unread);
            self.end(node);
        }
    }

    /// The text goes into an `Unread` node and is reported at the token at `at`. Text that ends at once gives nothing.
    /// The next token is the text's first code.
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
    /// Nothing goes on from text that ends at once, since that is no text, or from text that ends at code. So `ends` is asked about no token twice.
    fn take_text(&mut self, mut ends: impl FnMut(&Token) -> bool) {
        loop {
            let start = self.next_token_index;
            self.take_until(&mut ends);
            if start == self.next_token_index
                || self.next_token().is_some_and(is_code)
                || !self.take_to_code(goes_on_from_unread)
            {
                return;
            }
        }
    }

    /// The node holds the next token alone.
    fn leaf(&mut self, parent: NodeId, kind: NodeKind) {
        let node = self.start(parent, kind);
        self.advance();
        self.end(node);
    }

    /// The node starts at the next token.
    fn start(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        self.tree.add(parent, kind, self.next_token_index)
    }

    /// Only inside a declaration. The node ends at `code_end`.
    fn end(&mut self, node: NodeId) {
        self.tree.end(node, self.code_end);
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

    /// Each word is a name from here to the end of the innermost open block.
    fn add_reserved_names(&mut self, words: impl IntoIterator<Item = String>) {
        for word in words {
            if !self.reserved_names.contains(&word) {
                self.reserved_names.push(word);
            }
        }
    }

    /// Each reader of a value asks this first, since the word is that name wherever a value goes.
    fn is_reserved_name(&self) -> bool {
        self.next_token()
            .is_some_and(|token| self.reserved_names.contains(&token.text))
    }

    /// Takes all that stands before the next code, on this line or below it, when that code is `wanted`. Returns whether it is.
    /// The code may be the first word of a declaration line, which is past the text to read.
    fn take_to_code(&mut self, wanted: impl FnOnce(&Token) -> bool) -> bool {
        let index = self.find(self.next_token_index, is_code);
        let found = self.tree.tokens.get(index).is_some_and(wanted);
        if found {
            self.take_until(is_code);
        }
        found
    }

    /// Takes the next token, which the caller has seen, and after a token of code the spaces too. The readers of a declaration take tokens only here.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token follows, so one more is at most the length of the token list"
    )]
    fn advance(&mut self) {
        let line_break = self.peek() == Some(TokenKind::Newline);
        let code = self.next_token().is_some_and(is_code);
        self.next_token_index += 1;
        if code {
            self.code_end = self.next_token_index;
            self.take(TokenKind::Space);
        } else if line_break
            && self.place == Place::Declaration
            && matches!(self.line_kind(), LineKind::Code(Start::DeclarationLine))
        {
            self.take(TokenKind::Space);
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

    /// Asks `ends` once about each token but the spaces that `advance` takes with another, in order, so `ends` may count.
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

    /// The end of the text to read is an end too.
    fn require_end(&mut self, ends: impl FnOnce(&Token) -> bool) -> Result<(), Unexpected> {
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
    fn report(&mut self, index: usize, code: Code, reason: impl Into<String>) {
        let tokens = &self.tree.tokens;
        let offset = match tokens.get(index) {
            Some(token) => token.byte_offset,
            None => tokens
                .last()
                .map_or(0, |last| last.byte_offset + last.text.len()),
        };
        self.report_at(offset, code, reason);
    }

    /// `offset` counts bytes from the start of the source, and may be inside a token.
    fn report_at(&mut self, offset: usize, code: Code, reason: impl Into<String>) {
        let location = Location::of(self.path, self.lines.position(offset));
        self.problems.push(Problem::new(code, location, reason));
    }
}

fn starts_header_line(token: &Token) -> bool {
    let word = token.text.as_str();
    HEADER_WORDS.contains(&word) || OTHER_HEADER_WORDS.contains(&word)
}

/// Whether `token` starts text that `fam` doesn't read yet: a `(` or an operator, which a `.` and a `[` count as, where a value starts or after one, and a `with`, a comparison operator or a `=>` after a value.
fn starts_unread(token: &Token) -> bool {
    let text = token.text.as_str();
    match token.kind {
        TokenKind::OpenParen | TokenKind::Comparison | TokenKind::FatArrow => true,
        TokenKind::Name => text == "with",
        TokenKind::Unknown => matches!(text, "." | "[") || goes_on_after(token),
        _ => false,
    }
}

fn is_open_brace(token: &Token) -> bool {
    token.kind == TokenKind::OpenBrace
}

/// Whether a line that starts with `token` goes on from the value above it.
fn goes_on_from_value(token: &Token) -> bool {
    matches!(
        token.kind,
        TokenKind::Unknown
            | TokenKind::OpenBrace
            | TokenKind::Comparison
            | TokenKind::Equals
            | TokenKind::TripleEquals
            | TokenKind::FatArrow
    )
}

/// Whether a line that starts with `token` goes on from the text above it that `fam` doesn't read.
fn goes_on_from_unread(token: &Token) -> bool {
    token.text == "else" || token.kind == TokenKind::Colon || goes_on_from_value(token)
}

/// Whether text that `fam` doesn't read goes on over the end of a line that ends in `token`.
/// The lexer gives each character of `&&` as a token of its own, so such an operator counts by its last one.
/// More than the language's operators count, since unread text can't tell a `?` that ends a type from a ternary's.
fn goes_on_after(token: &Token) -> bool {
    match token.kind {
        TokenKind::Comma
        | TokenKind::Colon
        | TokenKind::Comparison
        | TokenKind::Equals
        | TokenKind::TripleEquals
        | TokenKind::FatArrow => true,
        TokenKind::Unknown => matches!(
            token.text.as_str(),
            "+" | "-" | "*" | "/" | "%" | "&" | "|" | "!" | "?"
        ),
        _ => false,
    }
}

/// A line break or a comment.
fn ends_line(token: &Token) -> bool {
    matches!(token.kind, TokenKind::Newline | TokenKind::Comment)
}

/// What opens a declaration's body or the block after a condition in text that isn't read: a `{`, unless it is right after an open bracket or an operator, where it starts a value or a type.
/// `may_open` says whether a `{` can open it before any other code.
fn opens_body(mut may_open: bool) -> impl FnMut(&Token) -> bool {
    move |token| {
        let opens = may_open && token.kind == TokenKind::OpenBrace;
        if is_code(token) {
            may_open = match token.text.as_str() {
                "(" | "[" => false,
                // Either may end a type.
                ">" | "?" => true,
                _ => !goes_on_after(token),
            };
        }
        opens
    }
}

/// What ends text that holds expressions: the `{` that opens the body or the block after it, or a token that `ends` it. The arms of each `match` in it are taken whole, as its other blocks are.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "`matches` is at most the number of tokens, and it goes down only from above 0"
)]
fn expressions_end(mut ends: impl FnMut(&Token) -> bool) -> impl FnMut(&Token) -> bool {
    let mut opens_body = opens_body(true);
    // How many `match`es are still to open their arms.
    let mut matches = 0_usize;
    // A `match` after a `.` is a method's name and has no arms.
    let mut after_dot = false;
    outside_braces(move |token| {
        if token.text == "match" && !after_dot {
            matches += 1;
        }
        if is_code(token) {
            after_dot = token.text == ".";
        }
        let mut opens = opens_body(token);
        if opens && matches > 0 {
            matches -= 1;
            opens = false;
        }
        opens || ends(token)
    })
}

/// What ends a declaration's header lines: the `{` of its body. One that starts a line is always the body's, so a header line that breaks off doesn't take it.
fn header_lines_end() -> impl FnMut(&Token) -> bool {
    expressions_end(starts_line(is_open_brace))
}

/// What ends text of a test that isn't read: the `}` of the body, or a line that starts with one of `TEST_LINE_WORDS`, also inside an open bracket. Its own blocks are taken whole.
fn test_line_end() -> impl FnMut(&Token) -> bool {
    let mut starts_test_line = starts_line(|token| TEST_LINE_WORDS.contains(&token.text.as_str()));
    outside_braces(move |token| starts_test_line(token) || token.kind == TokenKind::CloseBrace)
}

/// Says of each token in turn whether it is `wanted` and starts a line. The first one starts none.
fn starts_line(wanted: fn(&Token) -> bool) -> impl FnMut(&Token) -> bool {
    let mut at_start = false;
    move |token| {
        let found = at_start && wanted(token);
        if token.kind != TokenKind::Space {
            at_start = token.kind == TokenKind::Newline;
        }
        found
    }
}

/// What ends the text of a parameter's type or of its default value: the `,` or `)` after the parameter, the `{` of the body, or an `->` that isn't right after a `)`.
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
            // A `>=` may be the `>` that closes a `<` and the `=` of a default value.
            text => {
                closing.pop_if(|innermost| text.starts_with(*innermost));
            }
        }
        if is_code(token) {
            after_parentheses = token.kind == TokenKind::CloseParen;
        }
        false
    })
}

/// What ends a statement: a `}` it didn't open, or the end of a line it doesn't go on over. Its own blocks are taken whole.
/// `open` is as for `text_end`.
fn statement_end(open: usize) -> impl FnMut(&Token) -> bool {
    outside_braces(text_end(TokenKind::CloseBrace, goes_on_after, open))
}

/// What ends the text of a condition: the `{` that opens its block, or what ends a statement.
/// `open` is as for `text_end`.
fn condition_end(open: usize) -> impl FnMut(&Token) -> bool {
    expressions_end(text_end(TokenKind::CloseBrace, goes_on_after, open))
}

/// What ends text that may go on over several lines: a token of kind `closing`, or the end of a line.
/// The text goes on over a line's end while a `(` or `[` is open, or when `goes_on_over` says so of its last code.
/// It doesn't ask about the line below, which `Parser::take_text` does.
/// `open` says how many brackets are open before the text. Also then, text that starts at the end of a line ends at once.
/// It keeps the open brackets and the last code as it is asked, so each text needs a new one.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "`open` is at most the number of tokens, and it goes down only from above 0"
)]
fn text_end(
    closing: TokenKind,
    goes_on_over: fn(&Token) -> bool,
    mut open: usize,
) -> impl FnMut(&Token) -> bool {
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
            goes_on = open > 0 || goes_on_over(token);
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
pub(super) fn outside_braces(mut ends: impl FnMut(&Token) -> bool) -> impl FnMut(&Token) -> bool {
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
        TokenKind::Equals => "`=`",
        TokenKind::FatArrow => "`=>`",
        TokenKind::Comparison => "a comparison operator",
        TokenKind::Semicolon => "`;`",
        TokenKind::SingleQuoted => "a single-quoted string",
        TokenKind::BlockComment => "a block comment",
        TokenKind::TripleEquals => "`===`",
        TokenKind::ByteOrderMark => "a byte order mark",
        TokenKind::Unknown => "an unknown character",
    }
}
