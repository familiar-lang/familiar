use std::ops::Range;

use crate::problems::{LineStarts, Problem};
use lexer::Token;
pub(crate) use lexer::TokenKind;

mod lexer;
mod parser;
#[cfg(test)]
mod tests;

/// The words that start a declaration, after an optional `export` and an optional `private`.
pub(crate) const DECLARATION_KEYWORDS: [&str; 9] = [
    "type", "data", "enum", "const", "external", "provide", "function", "api", "test",
];

/// How a line starts a declaration: not at all, with a keyword, or with a keyword and then a name or a string.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Start {
    None,
    Keyword,
    Strong,
}

/// How `line`, a line's text without its line break, starts a declaration.
/// After spaces and tabs, an optional `export` and an optional `private`, in either order and each followed by spaces or tabs, the next word must be a keyword.
/// The start is strong when the next token after the keyword is a name or a string, closed or not. A line with a strong start is a declaration line.
pub(crate) fn declaration_start(line: &str) -> Start {
    let mut rest = line.trim_start_matches(is_space);
    for (first, second) in [("export", "private"), ("private", "export")] {
        if let Some(after) = after_prefix(rest, first) {
            rest = after_prefix(after, second).unwrap_or(after);
            break;
        }
    }
    let Some(after) = DECLARATION_KEYWORDS
        .iter()
        .find_map(|keyword| after_word(rest, keyword))
    else {
        return Start::None;
    };
    let next = after.trim_start_matches(is_space);
    if next.starts_with(starts_name) || next.starts_with('"') {
        Start::Strong
    } else {
        Start::Keyword
    }
}

/// The text after the word `word` and the spaces and tabs after it, when `text` starts with that word.
/// The word's end is what separates it from the next word: a keyword is all letters, so none can follow without a space or a tab.
fn after_prefix<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    after_word(text, word).map(|after| after.trim_start_matches(is_space))
}

/// The text after `word`, when `text` starts with it and the word ends there, as a name would.
fn after_word<'a>(text: &'a str, word: &str) -> Option<&'a str> {
    text.strip_prefix(word)
        .filter(|after| !after.starts_with(continues_name))
}

/// A space or a tab.
fn is_space(c: char) -> bool {
    c == ' ' || c == '\t'
}

/// A name starts with an ASCII letter.
fn starts_name(c: char) -> bool {
    c.is_ascii_alphabetic()
}

/// A name goes on with ASCII letters and digits.
fn continues_name(c: char) -> bool {
    c.is_ascii_alphanumeric()
}

/// A source's syntax tree and its problems.
pub(crate) struct Parse {
    #[cfg_attr(
        not(any(test, fuzzing)),
        expect(
            dead_code,
            reason = "no command reads the tree yet, and the tests and the fuzz targets do"
        )
    )]
    pub(crate) tree: Tree,
    pub(crate) problems: Vec<Problem>,
}

/// Parses `text`, the whole text of the source at `path`. Parsing never fails: any text gives a tree.
pub(crate) fn parse(path: &str, text: &str) -> Parse {
    let lines = LineStarts::new(text.as_bytes());
    parser::parse_file(path, &lines, lexer::lex(text))
}

/// A source's syntax tree, which keeps every character. Its tokens and nodes are flat lists, so nothing recurses over it.
pub(crate) struct Tree {
    tokens: Vec<Token>,
    nodes: Vec<Node>,
}

/// A node of a tree, made only by the tree that holds it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct NodeId(usize);

/// What a node is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(test, derive(strum::EnumIter))]
pub(crate) enum NodeKind {
    File,
    /// A declaration `fam` doesn't read yet, from its description comments to its last line.
    Declaration,
    /// A function, from its description comments to its last line.
    Function,
    /// The parentheses after a function's name and what they hold.
    Parameters,
    /// A function's `->` and the type after it.
    ReturnType,
    /// A function's braces and the statements in them.
    Body,
    /// A `return` and what it returns.
    Return,
    /// A string with its closing quote.
    String,
    /// An expression that breaks off, such as a string with no closing quote.
    Incomplete,
    /// A form the design allows and `fam` doesn't read yet.
    Unread,
    /// Text that recovery passed over, such as a run of top-level lines that aren't declarations.
    Skipped,
}

struct Node {
    kind: NodeKind,
    /// The node's tokens, as a range of the tree's token list.
    tokens: Range<usize>,
    children: Vec<NodeId>,
}

impl Tree {
    /// A tree of `tokens` with only its `File` node, which holds every token.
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

    /// Adds a node of `kind` as the last child of `parent`, and returns it. It starts at the token at `start` and holds nothing until `end` says where it ends.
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

    /// Ends the node before the token at `end`.
    fn end(&mut self, id: NodeId, end: usize) {
        self.node_mut(id).tokens.end = end;
    }

    /// The `File` node, which holds every token.
    #[expect(
        clippy::unused_self,
        reason = "the root is always the first node, and callers still ask the tree for it"
    )]
    pub(crate) fn root(&self) -> NodeId {
        NodeId(0)
    }

    /// What the node is.
    pub(crate) fn kind(&self, id: NodeId) -> NodeKind {
        self.node(id).kind
    }

    /// The node's children, in order.
    pub(crate) fn children(&self, id: NodeId) -> &[NodeId] {
        &self.node(id).children
    }

    /// The steps of a walk over the whole tree, in the order of the text.
    pub(crate) fn walk(&self) -> Walk<'_> {
        Walk {
            tree: self,
            at: 0,
            ahead: vec![Ahead::Enter(self.root())],
        }
    }

    /// The text of the node's tokens.
    #[cfg_attr(
        not(test),
        expect(dead_code, reason = "no command reads the tree yet, and the tests do")
    )]
    pub(crate) fn text_of(&self, id: NodeId) -> String {
        let range = &self.node(id).tokens;
        join(self.tokens.iter().skip(range.start).take(range.len()))
    }

    /// The text of every token, which is the source's text.
    #[cfg_attr(
        not(any(test, fuzzing)),
        expect(
            dead_code,
            reason = "no command reads the tree yet, and the tests and the fuzz target do"
        )
    )]
    pub(crate) fn text(&self) -> String {
        join(self.tokens.iter())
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

    /// Asserts that the root covers every token, that each node's children lie inside it, in order, without overlap,
    /// and that every node is reached exactly once from the root.
    #[cfg(any(test, fuzzing))]
    pub(crate) fn check_ranges(&self) {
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
                    end <= inner.start && inner.start <= inner.end && inner.end <= outer.end,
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
}

/// One step of a walk over a tree.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Step<'a> {
    /// A node starts.
    Enter(NodeKind),
    /// A token, with its text.
    Token(TokenKind, &'a str),
    /// The last node that started and hasn't ended ends.
    Leave,
}

/// A walk over a tree, which gives its steps in the order of the text.
pub(crate) struct Walk<'a> {
    tree: &'a Tree,
    /// The index of the next token.
    at: usize,
    /// The starts and ends of nodes still to give, the next one last.
    ahead: Vec<Ahead>,
}

/// The start or the end of a node that a walk hasn't given yet.
enum Ahead {
    Enter(NodeId),
    Leave(NodeId),
}

impl<'a> Iterator for Walk<'a> {
    type Item = Step<'a>;

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "a token is at `at`, so one more is at most the length of the token list"
    )]
    #[expect(
        clippy::expect_used,
        reason = "a node's tokens lie inside the tree's token list"
    )]
    fn next(&mut self) -> Option<Step<'a>> {
        let tree = self.tree;
        let until = match *self.ahead.last()? {
            Ahead::Enter(id) => tree.node(id).tokens.start,
            Ahead::Leave(id) => tree.node(id).tokens.end,
        };
        if self.at < until {
            let token = tree
                .tokens
                .get(self.at)
                .expect("a node's tokens lie inside the tree's token list");
            self.at += 1;
            return Some(Step::Token(token.kind, &token.text));
        }
        match self.ahead.pop()? {
            Ahead::Enter(id) => {
                self.ahead.push(Ahead::Leave(id));
                let children = tree.children(id).iter().rev();
                self.ahead
                    .extend(children.map(|&child| Ahead::Enter(child)));
                Some(Step::Enter(tree.kind(id)))
            }
            Ahead::Leave(_) => Some(Step::Leave),
        }
    }
}

/// The texts of `tokens`, joined.
fn join<'a>(tokens: impl Iterator<Item = &'a Token>) -> String {
    tokens.map(|token| token.text.as_str()).collect()
}
