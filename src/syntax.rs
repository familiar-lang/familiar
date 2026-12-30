use std::iter::Peekable;
use std::ops::Range;
use std::rc::Rc;

use crate::problems::{LineStarts, Location, Position, Problem};
pub(crate) use lexer::{Token, TokenKind};

mod lexer;
mod parser;
#[cfg(test)]
mod tests;

const DECLARATION_KEYWORDS: [&str; 9] = [
    "type", "data", "enum", "const", "external", "provide", "function", "api", "test",
];

/// A project can't use one yet, so no reason offers it.
const LATER_DECLARATION_KEYWORDS: [&str; 2] = ["main", "mcp"];

/// Unicode counts them as letters, but a reader can't see them.
const HANGUL_FILLERS: [char; 4] = ['\u{115f}', '\u{1160}', '\u{3164}', '\u{ffa0}'];

/// How a line starts a declaration: not at all, with one of `DECLARATION_KEYWORDS` and no word or string after it, or as a declaration line.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    None,
    Keyword,
    DeclarationLine,
}

/// `line` is a line's text without its line break.
/// Spaces and tabs may lead the line, `export` and `private` may come in either order, and spaces or tabs follow each.
/// A string that isn't closed still gives `Start::DeclarationLine`.
pub(crate) fn declaration_start(line: &str) -> Start {
    let mut rest = line.trim_start_matches(is_space_or_tab);
    for (first, second) in [("export", "private"), ("private", "export")] {
        if let Some(after) = after_prefix(rest, first) {
            rest = after_prefix(after, second).unwrap_or(after);
            break;
        }
    }
    let Some((keyword, after)) = DECLARATION_KEYWORDS
        .iter()
        .chain(&LATER_DECLARATION_KEYWORDS)
        .find_map(|keyword| Some((keyword, after_word(rest, keyword)?)))
    else {
        return Start::None;
    };
    let next = after.trim_start_matches(is_space_or_tab);
    if next.starts_with(starts_name) || next.starts_with('"') {
        Start::DeclarationLine
    } else if LATER_DECLARATION_KEYWORDS.contains(keyword) {
        // In other languages a program often starts with the call `main()`.
        Start::None
    } else {
        Start::Keyword
    }
}

/// Like `after_word`, but past the spaces and tabs after `word` too.
/// The word's end is what separates it from the next word: a keyword is all letters, so none can follow without a space or a tab.
fn after_prefix<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    after_word(text, word).map(|after| after.trim_start_matches(is_space_or_tab))
}

/// `None` unless `text` starts with `word` and the word ends there, as a name would.
fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    text.strip_prefix(word)
        .filter(|after| !after.starts_with(continues_name))
}

fn is_space_or_tab(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// Takes more than the design allows in a name, so a name in the wrong style is still one name, which `checker` judges.
fn starts_name(c: char) -> bool {
    c == '_' || (c.is_alphabetic() && !HANGUL_FILLERS.contains(&c))
}

fn continues_name(c: char) -> bool {
    starts_name(c) || c.is_numeric()
}

pub(crate) struct Parse {
    pub(crate) path: Rc<str>,
    pub(crate) tree: Tree,
    pub(crate) problems: Vec<Problem>,
    is_whole: bool,
    lines: LineStarts,
}

impl Parse {
    /// Whether parsing found no problem, also once `problems` were taken out.
    pub(crate) fn is_whole(&self) -> bool {
        self.is_whole
    }

    /// `token` is one of its tree's.
    pub(crate) fn position(&self, token: &Token) -> Position {
        self.lines.position(token.byte_offset)
    }

    /// `token` is one of its tree's.
    pub(crate) fn location(&self, token: &Token) -> Location {
        Location::of(&self.path, self.position(token))
    }
}

/// `text` is the whole text of the source at `path`.
pub(crate) fn parse(path: &str, text: &str) -> Parse {
    let lines = LineStarts::new(text.as_bytes());
    let (tree, problems) = parser::parse_file(path, &lines, lexer::lex(text));
    Parse {
        path: path.into(),
        tree,
        is_whole: problems.is_empty(),
        problems,
        lines,
    }
}

/// Its tokens and nodes are flat lists, so nothing recurses over it.
pub(crate) struct Tree {
    tokens: Vec<Token>,
    nodes: Vec<Node>,
}

/// Made only by the tree that holds its node.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct NodeId(usize);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(strum::EnumIter))]
pub(crate) enum NodeKind {
    /// Its children are its declarations, each from its description comments to its last line, and a `Skipped` node for each run of lines that aren't declarations.
    File,
    Function,
    /// Its own tokens are a `private` that it can't have, its keyword and its name, as far as each is there.
    Test,
    /// The parentheses after a function's name and what they hold.
    Parameters,
    /// A parameter's name, and its `:` and its type when it has them. A default value right after a type of one name is a `Skipped` child, from its `=` on.
    Parameter,
    /// A function's `->` and the type after it.
    ReturnType,
    /// The braces of a function or a test, and the statements or the lines in them.
    Body,
    Return,
    /// Its first child is its value, as for a `Let`, or an `Unread` node from the word after `expect` on for another kind of test. The text below a value that breaks off is a `Skipped` node: a child of the call or the comparison that is open there, or else of this node.
    Expect,
    /// Its one child is its value, a `Skipped` node when the text there starts none, or an `Unread` node from the `:` on when it has a type. It has none when its block ends where the value goes.
    Let,
    /// A new value for a name. Its one child is the value, as for a `Let`.
    Reassignment,
    /// A condition and its `Block`, the same again for each `else if`, then an `Else`. A condition is a value's own node, or a `Skipped` one when its text starts none. A part that is missing has no node. Text after the last block, or after an `else` with no `{`, is a `Skipped` child.
    If,
    /// The braces after a condition and the statements in them.
    Block,
    /// Like a `Block`, after an `else` with no condition.
    Else,
    /// A name where a value goes.
    Name,
    Int,
    Bool,
    /// A string with its closing quote.
    String,
    /// Its name is its own first token, and its children are its arguments and nothing else.
    Call,
    /// Its children are its two values and nothing else.
    Comparison,
    /// An expression that breaks off, such as a string with no closing quote or a call that isn't read to its `)`. Also a call or a comparison in the last argument before a `)` that is missing, and a use of a reserved word that a parameter or a local has as its name.
    Incomplete,
    /// A declaration or another form that the design allows and `fam` doesn't read yet, header lines that a function or a test can't have, or a value and the text that goes on from it, with the value's node as its child.
    Unread,
    /// Text that recovery passed over.
    Skipped,
}

struct Node {
    kind: NodeKind,
    /// A range of the tree's token list.
    tokens: Range<usize>,
    children: Vec<NodeId>,
}

impl Tree {
    /// Starts with only the `File` node, which holds every token.
    fn new(tokens: Vec<Token>) -> Self {
        let file = Node {
            kind: NodeKind::File,
            tokens: 0..tokens.len(),
            children: Vec::new(),
        };
        Self {
            tokens,
            nodes: vec![file],
        }
    }

    /// The node is `parent`'s last child. It starts at the token at `start` and holds nothing until `end` says where it ends.
    fn add(&mut self, parent: NodeId, kind: NodeKind, start: usize) -> NodeId {
        let id = NodeId(self.nodes.len());
        self.nodes.push(Node {
            kind,
            tokens: start..start,
            children: Vec::new(),
        });
        self.node_mut(parent).children.push(id);
        id
    }

    /// Puts a new node around `parent`'s last child. It starts where the child does, and `end` says where it ends.
    #[expect(
        clippy::expect_used,
        reason = "the caller has just added the child to `parent`"
    )]
    fn wrap_last(&mut self, parent: NodeId, kind: NodeKind) -> NodeId {
        let child = self
            .node_mut(parent)
            .children
            .pop()
            .expect("the caller has just added the child to `parent`");
        let id = self.add(parent, kind, self.node(child).tokens.start);
        self.node_mut(id).children.push(child);
        id
    }

    fn set_kind(&mut self, id: NodeId, kind: NodeKind) {
        self.node_mut(id).kind = kind;
    }

    /// The node ends before the token at `end`.
    fn end(&mut self, id: NodeId, end: usize) {
        self.node_mut(id).tokens.end = end;
    }

    #[expect(
        clippy::unused_self,
        reason = "the root is always the first node, and callers still ask the tree for it"
    )]
    pub(crate) fn root(&self) -> NodeId {
        NodeId(0)
    }

    pub(crate) fn kind(&self, id: NodeId) -> NodeKind {
        self.node(id).kind
    }

    pub(crate) fn children(&self, id: NodeId) -> &[NodeId] {
        &self.node(id).children
    }

    /// The first, when there are several.
    pub(crate) fn child(&self, id: NodeId, kind: NodeKind) -> Option<NodeId> {
        let mut children = self.children(id).iter().copied();
        children.find(|&child| self.kind(child) == kind)
    }

    /// The tokens in none of the node's children, without spaces, line breaks and comments.
    fn own(&self, id: NodeId) -> impl Iterator<Item = &Token> {
        let node = self.node(id);
        let children = || node.children.iter().map(|&child| &self.node(child).tokens);
        let starts = std::iter::once(node.tokens.start).chain(children().map(|child| child.end));
        let ends = children().map(|child| child.start).chain([node.tokens.end]);
        starts
            .zip(ends)
            .flat_map(|(start, end)| self.tokens.iter().take(end).skip(start))
            .filter(|token| is_code(token))
    }

    /// The word where a function, a `let` or a parameter gives its name, and `None` for a reserved one. When no `(` follows a function's word on its line, the name may be another word.
    pub(crate) fn declared_word(&self, id: NodeId) -> Option<&Token> {
        let mut own = self.own(id);
        let word = match self.kind(id) {
            NodeKind::Function => own.skip_while(|token| token.text != "function").nth(1),
            NodeKind::Let => own.nth(1),
            NodeKind::Parameter => own.next(),
            _ => None,
        };
        word.filter(|token| token.kind == TokenKind::Name)
    }

    /// Like `declared_word`, but `None` for a function when no `(` follows the word on its line.
    pub(crate) fn declared_name(&self, id: NodeId) -> Option<&Token> {
        if self.kind(id) == NodeKind::Function {
            self.child(id, NodeKind::Parameters)?;
        }
        self.declared_word(id)
    }

    /// The first of the node's own tokens, when it is a name: a value's, a call's or the one that gets a new value. The name that a node declares is `declared_name`.
    pub(crate) fn name(&self, id: NodeId) -> Option<&Token> {
        self.own(id)
            .next()
            .filter(|token| token.kind == TokenKind::Name)
    }

    /// The string that names a test. `None` when the text right after it is skipped, since that may be a part of the name, as in `"say "hi""`.
    pub(crate) fn test_name(&self, id: NodeId) -> Option<&Token> {
        let first = self.children(id).first().map(|&child| self.kind(child));
        if self.kind(id) != NodeKind::Test || first == Some(NodeKind::Skipped) {
            return None;
        }
        self.own(id).find(|token| token.kind == TokenKind::String)
    }

    /// Asks about the first word alone, since a function may be named `private`.
    pub(crate) fn is_private(&self, id: NodeId) -> bool {
        self.own(id)
            .next()
            .is_some_and(|token| token.text == "private")
    }

    /// The `)` or `}`, as `kind` says, that ends the node. `None` when the node breaks off before it.
    pub(crate) fn closing(&self, id: NodeId, kind: TokenKind) -> Option<&Token> {
        self.own(id).last().filter(|token| token.kind == kind)
    }

    /// A comparison's operator. `None` when it was written with a `=`.
    pub(crate) fn operator(&self, id: NodeId) -> Option<&Token> {
        self.own(id)
            .find(|token| token.kind == TokenKind::Comparison)
    }

    /// Whether one of the node's own tokens is of `kind`.
    pub(crate) fn holds(&self, id: NodeId, kind: TokenKind) -> bool {
        self.own(id).any(|token| token.kind == kind)
    }

    /// Whether one of the node's own tokens is `word`.
    pub(crate) fn holds_word(&self, id: NodeId, word: &str) -> bool {
        self.own(id).any(|token| token.text == word)
    }

    /// Whether one of the node's own tokens is a `}` that ends a block opened above the node.
    pub(crate) fn ends_block_above(&self, id: NodeId) -> bool {
        let ends = parser::outside_braces(|token| token.kind == TokenKind::CloseBrace);
        self.own(id).any(ends)
    }

    /// The name after a return type's `->` or a parameter's `:`. When the type isn't one name, an `Unread` child of the node says so.
    pub(crate) fn type_name(&self, id: NodeId) -> Option<&Token> {
        self.own(id)
            .skip_while(|token| !matches!(token.kind, TokenKind::Arrow | TokenKind::Colon))
            .nth(1)
    }

    /// Where a statement, a block or a value starts. The token may be a child's.
    /// `id` is a node below the root.
    #[expect(
        clippy::expect_used,
        reason = "every node below the root holds a token"
    )]
    pub(crate) fn first_token(&self, id: NodeId) -> &Token {
        self.tokens
            .get(self.node(id).tokens.start)
            .expect("every node below the root holds a token")
    }

    /// Whether an `if` breaks off where the `{` of a block goes. Each `else` of its own brings one block, and the `if` itself one more.
    pub(crate) fn lacks_block(&self, id: NodeId) -> bool {
        let kinds = self.children(id).iter().map(|&child| self.kind(child));
        let blocks = kinds.filter(|kind| matches!(kind, NodeKind::Block | NodeKind::Else));
        let elses = self.own(id).filter(|token| token.text == "else");
        blocks.count() <= elses.count()
    }

    /// Whether text that isn't read may hold a statement that declares a local or ends a block: it stands where a statement starts, which is below the code before it or right after a `{`, it ends below its own first line, or it has the first word of such a statement among its own tokens. A line break inside a block comment counts too.
    pub(crate) fn may_hold_statement(&self, id: NodeId) -> bool {
        let starts_statement = |token: &Token| {
            matches!(
                token.text.as_str(),
                "let" | "var" | "return" | "fail" | "unreachable"
            )
        };
        self.code_before(self.node(id).tokens.start)
            .is_none_or(|before| before.kind == TokenKind::OpenBrace)
            || self.text_of(id).contains('\n')
            || self.own(id).any(starts_statement)
    }

    /// The last code before the token at `index` on its line.
    fn code_before(&self, index: usize) -> Option<&Token> {
        let before = self.tokens.iter().take(index).rev();
        before
            .take_while(|token| token.kind != TokenKind::Newline)
            .find(|token| is_code(token))
    }

    /// Gives each node from `id` down as it starts and as it ends, in the order of the text.
    pub(crate) fn visits(&self, id: NodeId) -> Visits<'_> {
        Visits {
            tree: self,
            ahead: vec![Visit::Enter(id)],
        }
    }

    pub(crate) fn walk(&self) -> Walk<'_> {
        Walk {
            tree: self,
            next_token_index: 0,
            visits: self.visits(self.root()).peekable(),
        }
    }

    fn text_of(&self, id: NodeId) -> String {
        let range = &self.node(id).tokens;
        join(self.tokens.iter().skip(range.start).take(range.len()))
    }

    #[expect(
        clippy::expect_used,
        reason = "a `NodeId` is made only by the tree that holds its node"
    )]
    fn node(&self, id: NodeId) -> &Node {
        self.nodes
            .get(id.0)
            .expect("a `NodeId` is made only by the tree that holds its node")
    }

    #[expect(
        clippy::expect_used,
        reason = "a `NodeId` is made only by the tree that holds its node"
    )]
    fn node_mut(&mut self, id: NodeId) -> &mut Node {
        self.nodes
            .get_mut(id.0)
            .expect("a `NodeId` is made only by the tree that holds its node")
    }

    /// Asserts that the tree is sound: its ranges hold, each declaration line starts its own declaration, and it prints back `text`, the whole text it was parsed from.
    #[cfg(any(test, fuzzing))]
    pub(crate) fn check(&self, text: &str) {
        self.check_ranges();
        self.check_declaration_lines();
        assert_eq!(
            self.text_of(self.root()),
            text,
            "the tree prints back the text"
        );
    }

    /// Asserts that the root covers every token, that each node's children hold a token each and lie inside it, in order, without overlap, and that every node is reached exactly once from the root.
    #[cfg(any(test, fuzzing))]
    fn check_ranges(&self) {
        let root = self.root();
        assert_eq!(
            self.node(root).tokens,
            0..self.tokens.len(),
            "the root covers every token"
        );
        let mut reached = vec![false; self.nodes.len()];
        let mut stack = vec![root];
        while let Some(id) = stack.pop() {
            let outer = &self.node(id).tokens;
            let first_time = reached
                .get_mut(id.0)
                .is_some_and(|seen| !std::mem::replace(seen, true));
            assert!(first_time, "{id:?} is reached twice from the root");
            let mut end = outer.start;
            for &child in self.children(id) {
                let inner = &self.node(child).tokens;
                assert!(
                    end <= inner.start && inner.start < inner.end && inner.end <= outer.end,
                    "{child:?} at {inner:?} isn't inside {id:?} at {outer:?} after {end}"
                );
                end = inner.end;
                stack.push(child);
            }
        }
        assert!(
            reached.iter().all(|&seen| seen),
            "a node isn't reached from the root"
        );
    }

    /// Asserts that the first code of each declaration line is the first code of a node right below the root that isn't `Skipped`. A first line after a byte order mark isn't asked about. Only on a tree whose ranges hold.
    #[cfg(any(test, fuzzing))]
    fn check_declaration_lines(&self) {
        let nodes = self.children(self.root()).iter();
        let mut starts = nodes
            .filter(|&&id| self.kind(id) != NodeKind::Skipped)
            .filter_map(|&id| self.own(id).next())
            .map(|token| token.byte_offset);
        for line in self.tokens.split(|token| token.kind == TokenKind::Newline) {
            let text = join(line.iter());
            if declaration_start(&text) == Start::DeclarationLine {
                let first = line.iter().find(|token| is_code(token));
                let first = first.map(|token| token.byte_offset);
                // The lines and the nodes are both in the order of the text, so no start is asked about twice.
                assert!(
                    starts.any(|start| Some(start) == first),
                    "{text:?} doesn't start its own declaration"
                );
            }
        }
    }
}

pub(crate) enum Visit {
    Enter(NodeId),
    Leave(NodeId),
}

pub(crate) struct Visits<'a> {
    tree: &'a Tree,
    /// The starts and ends of nodes still to give, the next one last.
    ahead: Vec<Visit>,
}

impl Iterator for Visits<'_> {
    type Item = Visit;

    fn next(&mut self) -> Option<Visit> {
        let visit = self.ahead.pop()?;
        if let Visit::Enter(id) = visit {
            self.ahead.push(Visit::Leave(id));
            let children = self.tree.children(id).iter().rev();
            self.ahead
                .extend(children.map(|&child| Visit::Enter(child)));
        }
        Some(visit)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step<'a> {
    Enter(NodeKind),
    Token(TokenKind, &'a str),
    /// The last node that started and hasn't ended ends.
    Leave,
}

/// Gives the steps in the order of the text.
pub(crate) struct Walk<'a> {
    tree: &'a Tree,
    next_token_index: usize,
    visits: Peekable<Visits<'a>>,
}

impl<'a> Iterator for Walk<'a> {
    type Item = Step<'a>;

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token is at `next_token_index`, so one more is at most the length of the token list"
    )]
    #[expect(
        clippy::expect_used,
        reason = "a node's tokens lie inside the tree's token list"
    )]
    fn next(&mut self) -> Option<Step<'a>> {
        let tree = self.tree;
        let until = match *self.visits.peek()? {
            Visit::Enter(id) => tree.node(id).tokens.start,
            Visit::Leave(id) => tree.node(id).tokens.end,
        };
        if self.next_token_index < until {
            let token = tree
                .tokens
                .get(self.next_token_index)
                .expect("a node's tokens lie inside the tree's token list");
            self.next_token_index += 1;
            return Some(Step::Token(token.kind, &token.text));
        }
        Some(match self.visits.next()? {
            Visit::Enter(id) => Step::Enter(tree.kind(id)),
            Visit::Leave(_) => Step::Leave,
        })
    }
}

/// What a string says when a `{` in it is a character and only `\"` and `\\` are escapes, as in a test's name. `text` is its token's, from quote to quote. The error holds the byte offset in `text` of each `\` that starts no escape.
pub(crate) fn string_value(text: &str) -> Result<String, Vec<usize>> {
    let mut value = String::new();
    let mut unknown = Vec::new();
    let mut chars = text.char_indices().peekable();
    while let Some((offset, c)) = chars.next() {
        match c {
            // One of the two around the string. A `"` inside it goes with its `\`.
            '"' => {}
            '\\' => match chars.next_if(|&(_, c)| matches!(c, '"' | '\\')) {
                Some((_, escaped)) => value.push(escaped),
                None => unknown.push(offset),
            },
            _ => value.push(c),
        }
    }
    if unknown.is_empty() {
        Ok(value)
    } else {
        Err(unknown)
    }
}

/// Anything but a space, a line break or a comment.
fn is_code(token: &Token) -> bool {
    !matches!(
        token.kind,
        TokenKind::Space | TokenKind::Newline | TokenKind::Comment
    )
}

fn join<'a>(tokens: impl Iterator<Item = &'a Token>) -> String {
    tokens.map(|token| token.text.as_str()).collect()
}
