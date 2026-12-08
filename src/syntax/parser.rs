use std::ops::Range;

use super::lexer::{Token, TokenKind};
use super::{DECLARATION_KEYWORDS, Node, NodeId, NodeKind, Start, Tree, declaration_start};
use crate::problems::{Code, LineStarts, Location, Problem};

#[cfg(test)]
mod tests;

/// The tree of `tokens`, the tokens of the source at `path` whose line starts are `lines`, and its problems.
/// Each top-level line starts a declaration or belongs to a run of lines that aren't declarations, which is one problem.
pub(super) fn parse_file(
    path: &str,
    lines: &LineStarts,
    tokens: Vec<Token>,
) -> (Tree, Vec<Problem>) {
    let mut top_level = Vec::new();
    let mut problems = Vec::new();
    let mut open: Option<Node> = None;
    // The first token of the comment lines right above the current line, with no blank line between.
    let mut comments = None;
    for line in split_lines(&tokens) {
        let (start, offset) = match line.kind {
            LineKind::Blank => {
                comments = None;
                continue;
            }
            LineKind::Comment => {
                comments.get_or_insert(line.tokens.start);
                continue;
            }
            LineKind::Code(start, offset) => (start, offset),
        };
        let above = comments.take();
        if let Some(node) = open.as_mut()
            && stays_in(node.kind, start)
        {
            node.tokens.end = line.tokens.end;
            continue;
        }
        top_level.extend(open.take());
        let (kind, first) = if start == Start::None {
            problems.push(Problem::new(
                Code::NotADeclaration,
                Location::at(path, lines, offset),
                not_a_declaration_reason(),
            ));
            (NodeKind::Skipped, line.tokens.start)
        } else {
            (NodeKind::Declaration, above.unwrap_or(line.tokens.start))
        };
        open = Some(Node {
            kind,
            tokens: first..line.tokens.end,
            children: Vec::new(),
        });
    }
    top_level.extend(open);
    let file = Node {
        kind: NodeKind::File,
        tokens: 0..tokens.len(),
        children: (1..=top_level.len()).map(NodeId).collect(),
    };
    let nodes = std::iter::once(file).chain(top_level).collect();
    (Tree { tokens, nodes }, problems)
}

/// Whether a code line that starts a declaration as `start` stays in the open node of kind `kind`.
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

/// A line: its tokens up to its line break, without a leading byte order mark, and what it holds.
struct Line {
    tokens: Range<usize>,
    kind: LineKind,
}

enum LineKind {
    /// Nothing, or only spaces and tabs.
    Blank,
    /// A `//` comment after any spaces and tabs.
    Comment,
    /// Anything else: how the line starts a declaration, and the offset of its first token that isn't spaces or tabs.
    Code(Start, usize),
}

/// The lines of `tokens`. A block comment that spans line breaks belongs to the line it starts on.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a token's index is below the length of the token list, so one more fits in `usize`"
)]
fn split_lines(tokens: &[Token]) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut start = 0;
    let mut text = String::new();
    let mut first = None;
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::ByteOrderMark => start = index + 1,
            TokenKind::Newline => {
                lines.push(line(start..index, &text, first));
                start = index + 1;
                text.clear();
                first = None;
            }
            kind => {
                text.push_str(&token.text);
                if kind != TokenKind::Space {
                    first.get_or_insert((kind, token.start));
                }
            }
        }
    }
    lines.push(line(start..tokens.len(), &text, first));
    lines
}

/// The line of the tokens in `tokens`, whose text is `text` and whose first token that isn't spaces or tabs is `first`, as its kind and offset.
fn line(tokens: Range<usize>, text: &str, first: Option<(TokenKind, usize)>) -> Line {
    let kind = match first {
        None => LineKind::Blank,
        Some((TokenKind::Comment, _)) => LineKind::Comment,
        Some((_, offset)) => LineKind::Code(declaration_start(text), offset),
    };
    Line { tokens, kind }
}
