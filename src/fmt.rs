use crate::problems::{BYTE_ORDER_MARK, Location, Problem};
use crate::project::is_over_limit;
use crate::syntax::{NodeKind, Parse, Step, TokenKind};

#[cfg(any(test, fuzzing))]
pub(crate) mod properties;
#[cfg(test)]
mod tests;

const INDENT: &str = "    ";

const DECLARATION_KEYWORD_WIDTH: usize = 8;

const BLOCK_KEYWORD_WIDTH: usize = 6;

/// As many spaces as the widest keyword is long.
const PADDING: &str = "        ";

/// `None` when the source has a problem from parsing.
/// A text stops at the end of the line that takes it over the limit on size, so it is still over it, and `project::write` refuses it.
fn format(parse: &Parse) -> Option<String> {
    if !parse.is_whole() {
        return None;
    }
    let mut layout = Layout::default();
    for step in parse.tree.walk() {
        layout.step(step);
    }
    let mut text = layout.byte_order_mark.to_owned();
    print(&layout.lines, &mut text);
    Some(text)
}

/// The text `fam fmt` would write, as `format` gives it, or `None` when the source has a problem from parsing or is already in the one format.
pub(crate) fn rewrite(text: &str, parse: &Parse) -> Option<String> {
    format(parse).filter(|formatted| formatted != text)
}

/// `None` when the source has a problem from parsing or is already in the one format.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a text held in memory has fewer than `usize::MAX` lines"
)]
pub(crate) fn check(text: &str, parse: &Parse) -> Option<Problem> {
    let formatted = rewrite(text, parse)?;
    let same = text
        .split_inclusive('\n')
        .zip(formatted.split_inclusive('\n'))
        .take_while(|(had, wanted)| had == wanted)
        .count();
    // Past the end of the formatted text, the line shown is empty.
    let line = formatted
        .split_inclusive('\n')
        .nth(same)
        .unwrap_or_default();
    let line = line.strip_suffix('\n').unwrap_or(line);
    // Only a first line can start with the byte order mark, and both texts have it or neither does, so only the line shown leaves it out.
    let line = match same {
        0 => line.strip_prefix(BYTE_ORDER_MARK).unwrap_or(line),
        _ => line,
    };
    Some(Problem::format(Location::line(&parse.path, same + 1), line))
}

pub(crate) fn trim_comment(text: &str) -> &str {
    text.trim_end_matches([' ', '\r'])
}

struct Line<'a> {
    depth: usize,
    blank_above: bool,
    /// Each is a token's text, one space, or the spaces that pad the line's first word.
    pieces: Vec<&'a str>,
}

/// Only for the walk of a source with no problem from parsing, whose brackets match.
#[derive(Default)]
struct Layout<'a> {
    /// Empty when the source has none. It is in no line.
    byte_order_mark: &'a str,
    lines: Vec<Line<'a>>,
    /// The innermost last.
    open_nodes: Vec<NodeKind>,
    /// How many `{` and `(` are open.
    depth: usize,
    /// Never a space, a line break or the byte order mark.
    last: Option<TokenKind>,
    /// Counted since `last`.
    breaks: usize,
    /// Whether a declaration or a statement started after `last`.
    starts_item: bool,
}

impl<'a> Layout<'a> {
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the line breaks are at most the number of tokens"
    )]
    fn step(&mut self, step: Step<'a>) {
        match step {
            Step::Enter(kind) => {
                if self.holds_items() {
                    self.starts_item = true;
                }
                self.open_nodes.push(kind);
            }
            Step::Leave => {
                self.open_nodes.pop();
            }
            Step::Token(TokenKind::ByteOrderMark, text) => self.byte_order_mark = text,
            Step::Token(TokenKind::Space, _) => {}
            Step::Token(TokenKind::Newline, _) => self.breaks += 1,
            Step::Token(TokenKind::Comment, text) => {
                self.place_token(TokenKind::Comment, trim_comment(text));
            }
            Step::Token(kind, text) => self.place_token(kind, text),
        }
    }

    /// Whether the innermost node holds declarations or statements.
    fn holds_items(&self) -> bool {
        matches!(
            self.open_nodes.last(),
            Some(NodeKind::File | NodeKind::Body | NodeKind::Block | NodeKind::Else)
        )
    }

    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the depth is at most the number of tokens"
    )]
    #[expect(
        clippy::expect_used,
        reason = "a source with no problem from parsing closes only what it opened"
    )]
    fn place_token(&mut self, kind: TokenKind, text: &'a str) {
        if matches!(kind, TokenKind::CloseParen | TokenKind::CloseBrace) {
            self.depth = self
                .depth
                .checked_sub(1)
                .expect("a source with no problem from parsing closes only what it opened");
        }
        let starts_line = self.starts_line(kind);
        match (self.last, self.lines.last_mut()) {
            (Some(last), Some(line)) if !starts_line => {
                if spaced(last, kind) {
                    line.pieces.push(" ");
                }
                line.pieces.push(text);
            }
            _ => {
                let mut pieces = vec![text];
                pieces.extend(PADDING.get(text.len()..self.keyword_width(kind)));
                self.lines.push(Line {
                    depth: self.depth,
                    blank_above: self.blank_above(kind),
                    pieces,
                });
            }
        }
        if matches!(kind, TokenKind::OpenParen | TokenKind::OpenBrace) {
            self.depth += 1;
        }
        self.last = Some(kind);
        self.breaks = 0;
        self.starts_item = false;
    }

    fn starts_line(&self, kind: TokenKind) -> bool {
        // The arms overlap, so the exceptions come first.
        match (self.last, kind) {
            (None, _) => true,
            (_, TokenKind::Comment) => self.breaks > 0,
            (Some(TokenKind::OpenBrace), TokenKind::CloseBrace) => false,
            (Some(TokenKind::Comment), _) | (_, TokenKind::CloseBrace) => true,
            (_, TokenKind::OpenBrace) => self
                .open_nodes
                .ends_with(&[NodeKind::Function, NodeKind::Body]),
            _ => self.starts_item,
        }
    }

    /// The width that a token of `kind` is padded to when it starts a line, or 0 when it isn't padded.
    fn keyword_width(&self, kind: TokenKind) -> usize {
        match self.open_nodes.as_slice() {
            [.., NodeKind::Test] if kind != TokenKind::Comment => DECLARATION_KEYWORD_WIDTH,
            [.., NodeKind::Test, NodeKind::Body, _] => BLOCK_KEYWORD_WIDTH,
            _ => 0,
        }
    }

    /// `next` starts a line.
    fn blank_above(&self, next: TokenKind) -> bool {
        let starts_declaration = self.starts_item && self.depth == 0;
        (self.breaks > 1 || starts_declaration)
            && !matches!(next, TokenKind::OpenBrace | TokenKind::CloseBrace)
            && (self.starts_item || self.holds_items())
            && self
                .lines
                .last()
                .is_some_and(|above| above.depth == self.depth)
    }
}

fn spaced(last: TokenKind, next: TokenKind) -> bool {
    match (last, next) {
        (_, TokenKind::Comment) => true,
        (
            _,
            TokenKind::OpenParen
            | TokenKind::CloseParen
            | TokenKind::CloseBrace
            | TokenKind::Colon
            | TokenKind::Comma,
        )
        | (TokenKind::OpenParen, _) => false,
        _ => true,
    }
}

fn print(lines: &[Line], text: &mut String) {
    for line in lines {
        // The spaces before nested blocks grow with the square of the source.
        if is_over_limit(text) {
            return;
        }
        if line.blank_above {
            text.push('\n');
        }
        for _ in 0..line.depth {
            text.push_str(INDENT);
        }
        text.extend(line.pieces.iter().copied());
        text.push('\n');
    }
}
