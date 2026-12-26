use super::lexer::{Token, TokenKind};
use super::{
    DECLARATION_KEYWORDS, NodeId, NodeKind, Start, Tree, declaration_start, is_code, join,
};
use crate::problems::{Code, LineStarts, Location, Problem, listed};

#[cfg(test)]
mod tests;

const HEADER_WORDS: [&str; 4] = ["uses", "fails", "requires", "ensures"];

/// The first release's header words that no function has. A later one, such as `limit`, is a likely name too, so it isn't here.
const OTHER_HEADER_WORDS: [&str; 5] = ["audit", "where", "access", "caller", "gives"];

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

/// Steps back only when a function ends, to the end of that function's last line with code.
struct Parser<'a> {
    path: &'a str,
    lines: &'a LineStarts,
    tree: Tree,
    problems: Vec<Problem>,
    /// At the end of the file, the number of tokens.
    next_token_index: usize,
    /// The index after the last token `advance` took that isn't a space, a line break or a comment.
    code_end: usize,
    place: Place,
    /// The reserved words that are names in scope in the function being read, or may be, in the text of its first lines that was skipped. Each is there once, in the order given.
    reserved_names: Vec<String>,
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
        self.reserved_names.clear();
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
            if self.require_end(ends_line).is_err() {
                // Not `skip`: the function ends with this line, so the line below is a top-level line.
                let start = self.next_token_index;
                self.take_until(ends_line);
                let skipped = self.tree.add(node, NodeKind::Skipped, start);
                self.end(skipped);
            }
        }
        // `file` still has to read a declaration line that ended the function, and the comments above it.
        self.next_token_index = self.line_end(self.code_end);
        self.place = Place::TopLevel;
        self.tree.end(node, self.next_token_index);
    }

    /// Reads from the function's name up to the `{` of its body.
    fn signature(&mut self, function: NodeId) -> Result<(), Unexpected> {
        self.take(TokenKind::Space);
        self.name(
            "the function's name",
            |token| token.kind != TokenKind::Space,
            &[TokenKind::OpenParen],
        )?;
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
            self.header_lines(function);
        }
        if self.peek() == Some(TokenKind::OpenBrace) {
            Ok(())
        } else {
            Err(self.expected("`{`"))
        }
    }

    /// The next token is the first line's word. Only that line gives a problem, since the lines under it aren't read.
    fn header_lines(&mut self, function: NodeId) {
        let start = self.next_token_index;
        match self.next_word() {
            Some(word) if OTHER_HEADER_WORDS.contains(&word) => {
                let own = listed(&HEADER_WORDS, "and");
                let reason =
                    format!("A function has no `{word}` line. Its header lines are {own}.");
                self.report(start, Code::HeaderLine, reason);
            }
            _ => self.report_unread(start, "header lines"),
        }
        let node = self.tree.add(function, NodeKind::Unread, start);
        self.take_until(header_lines_end());
        self.end(node);
    }

    /// Takes the name a declaration, a parameter or a local gives, and what stands after it up to a token that `ends_gap`.
    /// A reserved word is taken and returned, and is a problem when one of `followed_by` comes next. When something else does, the caller finds that and reports it.
    fn name(
        &mut self,
        what: &str,
        ends_gap: fn(&Token) -> bool,
        followed_by: &[TokenKind],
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
        self.take_until(ends_gap);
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
        let reserved = self.name("a parameter's name", is_code, &[TokenKind::Colon])?;
        self.add_reserved_names(reserved);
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
        if matches!(
            self.peek(),
            Some(
                TokenKind::OpenParen
                    | TokenKind::Unknown
                    | TokenKind::Comparison
                    | TokenKind::Equals
                    | TokenKind::FatArrow
            )
        ) {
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
        let ends = text_end(TokenKind::OpenBrace, |_| false, 0);
        self.unread(after_name, node, "this return type", ends);
        self.end(node);
        Ok(())
    }

    /// The next token is the `{`. A body with no `}` runs to the end of the text to read, and so does each block open there.
    fn body(&mut self, function: NodeId) {
        let open = self.next_token_index;
        let body = self.tree.add(function, NodeKind::Body, open);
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
        self.take(TokenKind::Space);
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
        let node = self.tree.add(parent, kind, self.next_token_index);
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
            self.take(TokenKind::Space);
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
                let node = self.tree.add(parent, NodeKind::If, start);
                return self.condition(node);
            }
            Some("return") => self.return_statement(parent),
            Some("let") if self.after_next().is_some_and(|token| token.text == "_") => {
                self.unread(start, parent, "`let _`", statement_end(0));
            }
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

    /// Whether the next token is a name with a `=` after it on its line.
    fn gives_new_value(&self) -> bool {
        let after = self.after_next().map(|token| token.kind);
        self.peek() == Some(TokenKind::Name) && after == Some(TokenKind::Equals)
    }

    /// The next token is the `return`.
    fn return_statement(&mut self, parent: NodeId) {
        let node = self
            .tree
            .add(parent, NodeKind::Return, self.next_token_index);
        self.advance();
        self.take(TokenKind::Space);
        if !self.next_token().is_none_or(statement_end(0)) {
            self.last_expression(node);
        }
        self.end(node);
    }

    /// The next token is the `let`. When it breaks off before its `=`, all of it is skipped.
    fn let_statement(&mut self, parent: NodeId) {
        let node = self.tree.add(parent, NodeKind::Let, self.next_token_index);
        self.advance();
        self.take(TokenKind::Space);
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
            |token| token.kind != TokenKind::Space,
            &[TokenKind::Equals, TokenKind::Colon],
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
        let node = self
            .tree
            .add(parent, NodeKind::Reassignment, self.next_token_index);
        self.advance();
        self.take(TokenKind::Space);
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
        if self.expression(parent, statement_end) {
            if self.require_end(statement_end(0)).is_ok() && self.take_to_code(goes_on_from_value) {
                self.expected("a statement");
            }
            self.rest_of_value(parent, statement_end(0));
        }
    }

    /// Reads one expression into a node, `parent`'s last child, and reports what is wrong with it. A comment between the code before it and its first token counts as one inside it.
    /// Returns whether all of it is read, and has then taken the spaces after it. When it isn't, the text is taken up to what `ends` gives for the number of brackets that are open.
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

    /// Ends the comparison whose second value was just read. Takes the spaces after the value, or in a call all that stands before the next code.
    /// When the value ended no comparison, takes an operator there too, up to the next code. Returns whether a second value has to follow.
    fn comparison(&mut self, parent: NodeId, open: &mut Vec<NodeId>) -> bool {
        let ended = open.pop_if(|id| self.tree.kind(*id) == NodeKind::Comparison);
        if let Some(comparison) = ended {
            self.end(comparison);
        }
        if open.is_empty() {
            self.take(TokenKind::Space);
        } else {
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
        let node = self.tree.add(parent, NodeKind::Call, self.next_token_index);
        self.advance();
        self.take(TokenKind::Space);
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
                Some(self.tree.add(parent, kind, index))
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
    /// Nothing goes on from text that ends at once, since that is no text, or from text that ends at code. So `ends` is asked about each token once.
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
        let node = self.tree.add(parent, kind, self.next_token_index);
        self.advance();
        self.end(node);
    }

    /// Only inside a function. The node ends at `code_end`.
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
        let code = self.next_token().is_some_and(is_code);
        self.next_token_index += 1;
        if code {
            self.code_end = self.next_token_index;
        }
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

/// What opens a function's body or the block after a condition in text that isn't read: a `{`, unless it is right after an open bracket or an operator, where it starts a value or a type.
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

/// What ends a function's header lines: the `{` of its body. One that starts a line is always the body's, so a header line that breaks off doesn't take it.
fn header_lines_end() -> impl FnMut(&Token) -> bool {
    let mut starts_line = false;
    expressions_end(move |token| {
        let opens = starts_line && is_open_brace(token);
        if token.kind != TokenKind::Space {
            starts_line = token.kind == TokenKind::Newline;
        }
        opens
    })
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
