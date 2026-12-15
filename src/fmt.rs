use crate::problems::{BYTE_ORDER_MARK, Location, Problem};
use crate::syntax::{NodeKind, Parse, Step, TokenKind};

#[cfg(any(test, fuzzing))]
pub(crate) mod properties;
#[cfg(test)]
mod tests;

/// One level of indentation.
const INDENT: &str = "    ";

/// The text of the source in the one format, or `None` when the source has any problem.
pub(crate) fn format(parse: &Parse) -> Option<String> {
    if !parse.problems.is_empty() {
        return None;
    }
    let mut layout = Layout::default();
    for step in parse.tree.walk() {
        layout.step(step);
    }
    let mut text = layout.mark.to_owned();
    print(&layout.lines, &mut text);
    Some(text)
}

/// The text `fam fmt` writes for the source whose text is `text` and whose parse is `parse`, or `None` when it has a problem or is already in the one format.
pub(crate) fn rewrite(text: &str, parse: &Parse) -> Option<String> {
    format(parse).filter(|formatted| formatted != text)
}

/// The format problem at the first line `format` would change in `text`, the source at `path` whose parse is `parse`, or `None` when it has none or the source has a problem.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "a text held in memory has fewer than `usize::MAX` lines"
)]
pub(crate) fn check(path: &str, text: &str, parse: &Parse) -> Option<Problem> {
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
    Some(Problem::format(Location::line(path, same + 1), line))
}

/// A comment without the spaces and CRs at its end.
pub(crate) fn trim_comment(text: &str) -> &str {
    text.trim_end_matches([' ', '\r'])
}

/// A line of the format.
struct Line<'a> {
    /// How many levels it is indented.
    depth: usize,
    /// Whether a blank line comes above it.
    blank_above: bool,
    /// The pieces that belong together, each a token's text or one space.
    group: Vec<&'a str>,
}

/// Turns the steps of a walk into lines. The source has no problem, so its brackets match.
#[derive(Default)]
struct Layout<'a> {
    /// The byte order mark, or nothing. It is in no line.
    mark: &'a str,
    lines: Vec<Line<'a>>,
    /// The nodes that haven't ended, the innermost last.
    nodes: Vec<NodeKind>,
    /// How many `{` and `(` are open.
    depth: usize,
    /// The last token that isn't a space, a line break or the byte order mark.
    last: Option<TokenKind>,
    /// How many line breaks the source has after `last`.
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
                self.nodes.push(kind);
            }
            Step::Leave => {
                self.nodes.pop();
            }
            Step::Token(TokenKind::ByteOrderMark, text) => self.mark = text,
            Step::Token(TokenKind::Space, _) => {}
            Step::Token(TokenKind::Newline, _) => self.breaks += 1,
            Step::Token(TokenKind::Comment, text) => {
                self.token(TokenKind::Comment, trim_comment(text));
            }
            Step::Token(kind, text) => self.token(kind, text),
        }
    }

    /// Whether the innermost node holds declarations or statements.
    fn holds_items(&self) -> bool {
        matches!(self.nodes.last(), Some(NodeKind::File | NodeKind::Body))
    }

    /// Puts a token on a new line or at the end of the last one.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the depth is at most the number of tokens"
    )]
    #[expect(
        clippy::expect_used,
        reason = "a source with no problem closes only what it opened"
    )]
    fn token(&mut self, kind: TokenKind, text: &'a str) {
        if matches!(kind, TokenKind::CloseParen | TokenKind::CloseBrace) {
            self.depth = self
                .depth
                .checked_sub(1)
                .expect("a source with no problem closes only what it opened");
        }
        let starts_line = self.starts_line(kind);
        match (self.last, self.lines.last_mut()) {
            (Some(last), Some(line)) if !starts_line => {
                if spaced(last, kind) {
                    line.group.push(" ");
                }
                line.group.push(text);
            }
            _ => self.lines.push(Line {
                depth: self.depth,
                blank_above: self.keeps_blank(kind),
                group: vec![text],
            }),
        }
        if matches!(kind, TokenKind::OpenParen | TokenKind::OpenBrace) {
            self.depth += 1;
        }
        self.last = Some(kind);
        self.breaks = 0;
        self.starts_item = false;
    }

    /// Whether the next token, of `kind`, starts a line. The first arm that matches decides, so the exceptions come first.
    fn starts_line(&self, kind: TokenKind) -> bool {
        match (self.last, kind) {
            (None, _) => true,
            (_, TokenKind::Comment) => self.breaks > 0,
            (Some(TokenKind::OpenBrace), TokenKind::CloseBrace) => false,
            (_, TokenKind::OpenBrace | TokenKind::CloseBrace)
            | (Some(TokenKind::Comment | TokenKind::OpenBrace | TokenKind::CloseBrace), _) => true,
            _ => self.starts_item,
        }
    }

    /// Whether a blank line stays above the next token, of `kind`, which starts a line.
    fn keeps_blank(&self, kind: TokenKind) -> bool {
        self.breaks > 1
            && !matches!(kind, TokenKind::OpenBrace | TokenKind::CloseBrace)
            && (self.starts_item || self.holds_items())
            && self
                .lines
                .last()
                .is_some_and(|above| above.depth == self.depth)
    }
}

/// Whether a space comes before a token of kind `next` on a line, right after one of kind `last`.
fn spaced(last: TokenKind, next: TokenKind) -> bool {
    match (last, next) {
        (_, TokenKind::Comment) => true,
        (_, TokenKind::OpenParen | TokenKind::CloseParen | TokenKind::CloseBrace)
        | (TokenKind::OpenParen, _) => false,
        _ => true,
    }
}

/// Writes `lines` to `text`: each with its blank line, its indentation, its group on one line and an LF.
fn print(lines: &[Line], text: &mut String) {
    for line in lines {
        if line.blank_above {
            text.push('\n');
        }
        for _ in 0..line.depth {
            text.push_str(INDENT);
        }
        text.extend(line.group.iter().copied());
        text.push('\n');
    }
}
