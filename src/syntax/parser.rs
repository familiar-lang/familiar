use std::ops::Range;

use super::lexer::{Token, TokenKind};
use super::{DECLARATION_KEYWORDS, Node, NodeKind, Parse, Start, Tree, declaration_start};
use crate::problems::{Code, LineStarts, Location, Problem};

#[cfg(test)]
mod tests;

/// The tree of `tokens`, the tokens of the source at `path` whose line starts are `lines`, and its problems.
/// Each top-level line starts a declaration or belongs to a run of lines that aren't declarations, which is one problem.
pub(super) fn parse_file(path: &str, lines: &LineStarts, tokens: Vec<Token>) -> Parse {
    let mut top_level: Vec<Node> = Vec::new();
    let mut problems = Vec::new();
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
            LineKind::Code { start, offset } => (start, offset),
        };
        let above = comments.take();
        if let Some(node) = top_level.last_mut()
            && stays_in(node.kind, start)
        {
            node.tokens.end = line.tokens.end;
            continue;
        }
        let (kind, from) = if start == Start::None {
            problems.push(Problem::new(
                Code::NotADeclaration,
                Location::at(path, lines, offset),
                not_a_declaration_reason(),
            ));
            (NodeKind::Skipped, line.tokens.start)
        } else {
            (NodeKind::Declaration, above.unwrap_or(line.tokens.start))
        };
        top_level.push(Node {
            kind,
            tokens: from..line.tokens.end,
            children: Vec::new(),
        });
    }
    Parse {
        tree: Tree::new(tokens, top_level),
        problems,
    }
}

/// Whether a code line that starts a declaration as `start` stays in the last node, of kind `kind`.
/// A run of lines that aren't declarations ends at any declaration line, and a declaration at the next strong one.
fn stays_in(kind: NodeKind, start: Start) -> bool {
    match kind {
        NodeKind::Skipped => start == Start::None,
        NodeKind::Declaration | NodeKind::File => start != Start::Strong,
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
    Code { start: Start, offset: usize },
}

/// The lines of `tokens`. A block comment that spans line breaks belongs to the line it starts on.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a token's index is below the length of the token list, so one more fits in `usize`"
)]
fn split_lines(tokens: &[Token]) -> Vec<Line> {
    let mut lines = Vec::new();
    let mut line_start = 0;
    let mut text = String::new();
    let mut first_code = None;
    for (index, token) in tokens.iter().enumerate() {
        match token.kind {
            TokenKind::ByteOrderMark => line_start = index + 1,
            TokenKind::Newline => {
                lines.push(Line::new(line_start..index, &text, first_code));
                line_start = index + 1;
                text.clear();
                first_code = None;
            }
            kind => {
                text.push_str(&token.text);
                if kind != TokenKind::Space {
                    first_code.get_or_insert((kind, token.start));
                }
            }
        }
    }
    lines.push(Line::new(line_start..tokens.len(), &text, first_code));
    lines
}

impl Line {
    /// The line of the tokens in `tokens`, whose text is `text` and whose first token that isn't spaces or tabs is `first_code`, as its kind and offset.
    fn new(tokens: Range<usize>, text: &str, first_code: Option<(TokenKind, usize)>) -> Self {
        let kind = match first_code {
            None => LineKind::Blank,
            Some((TokenKind::Comment, _)) => LineKind::Comment,
            Some((_, offset)) => LineKind::Code {
                start: declaration_start(text),
                offset,
            },
        };
        Self { tokens, kind }
    }
}
