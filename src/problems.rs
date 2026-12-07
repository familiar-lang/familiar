use std::fmt;
use std::io::Write;

#[cfg(test)]
mod tests;

/// The exit code of a tool error.
const EXIT_CODE: u8 = 2;

/// The bytes of a byte order mark at the start of a file.
const BYTE_ORDER_MARK: &[u8] = b"\xEF\xBB\xBF";

/// The offset where a file's text starts, after a leading byte order mark, and the text from there.
pub(crate) fn after_byte_order_mark(bytes: &[u8]) -> (usize, &[u8]) {
    match bytes.strip_prefix(BYTE_ORDER_MARK) {
        Some(text) => (BYTE_ORDER_MARK.len(), text),
        None => (0, bytes),
    }
}

/// A problem code, the one table of them. The discriminant is the code's number, and a number is never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[repr(u16)]
pub(crate) enum Code {
    NotUtf8 = 1,
    LanguageLine = 2,
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "the design fixes FAM0031 for an unhandled failure, and no stage reports it yet"
        )
    )]
    UnhandledFailure = 31,
}

impl Code {
    /// A short lowercase phrase. A name written in capitals, such as UTF-8, keeps them.
    fn title(self) -> &'static str {
        match self {
            Code::NotUtf8 => "not UTF-8",
            Code::LanguageLine => "language line",
            Code::UnhandledFailure => "unhandled failure",
        }
    }
}

/// `FAM` and the number in four digits, as in `FAM0031`.
impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FAM{:04}", *self as u16)
    }
}

/// A line and a column, each counted from 1. A column counts UTF-8 code units from the line's start.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Position {
    line: usize,
    column: usize,
}

/// Where each line of a file starts, found once, so that each position is a binary search.
pub(crate) struct LineStarts {
    starts: Vec<usize>,
}

impl LineStarts {
    /// Line 1 starts after a leading byte order mark, as an editor shows it.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "an offset in a file held in memory is below `usize::MAX`"
    )]
    pub(crate) fn new(bytes: &[u8]) -> Self {
        let (first, _) = after_byte_order_mark(bytes);
        let breaks = bytes
            .iter()
            .enumerate()
            .filter(|&(_, &byte)| byte == b'\n')
            .map(|(offset, _)| offset + 1);
        Self {
            starts: std::iter::once(first).chain(breaks).collect(),
        }
    }

    /// The position of the byte at `offset`, or of the file's end when `offset` is its length.
    /// An offset inside a byte order mark is line 1, column 1.
    #[expect(
        clippy::arithmetic_side_effects,
        reason = "the line's start is at most `offset`, and an offset in a file held in memory is below `usize::MAX`"
    )]
    pub(crate) fn position(&self, offset: usize) -> Position {
        let line = self.starts.partition_point(|&start| start <= offset);
        match line.checked_sub(1).and_then(|index| self.starts.get(index)) {
            Some(&start) => Position {
                line,
                column: offset - start + 1,
            },
            None => Position { line: 1, column: 1 },
        }
    }
}

/// A path, relative to the project folder with `/`, and the position in it for a problem with a place in the file.
/// Locations order by the path's bytes, then by position, a whole file first.
#[derive(PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Location {
    path: String,
    position: Option<Position>,
}

impl Location {
    /// The whole file at `path`.
    pub(crate) fn file(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            position: None,
        }
    }

    /// The byte at `offset` in the file at `path`, whose line starts are `lines`.
    pub(crate) fn at(path: &str, lines: &LineStarts, offset: usize) -> Self {
        Self {
            path: path.to_owned(),
            position: Some(lines.position(offset)),
        }
    }
}

/// The escaped path, then `:` and the line when there is a position.
impl fmt::Display for Location {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}", escape(&self.path))?;
        match self.position {
            Some(position) => write!(f, ":{}", position.line),
            None => Ok(()),
        }
    }
}

/// What `fam` reports about the code: a code, a location and a reason. The title comes from the code.
pub(crate) struct Problem {
    code: Code,
    location: Location,
    reason: String,
}

impl Problem {
    pub(crate) fn new(code: Code, location: Location, reason: impl Into<String>) -> Self {
        Self {
            code,
            location,
            reason: reason.into(),
        }
    }
}

/// The problems of one run, in order. Problem text renders from it.
pub(crate) struct Report {
    problems: Vec<Problem>,
}

impl Report {
    /// Orders the problems by location, then by code.
    pub(crate) fn new(mut problems: Vec<Problem>) -> Self {
        problems.sort_by(|a, b| (&a.location, a.code).cmp(&(&b.location, b.code)));
        Self { problems }
    }

    /// Each problem's block, then a count, or `no problems` when there are none.
    pub(crate) fn text(&self) -> String {
        let blocks: String = self
            .problems
            .iter()
            .map(|problem| {
                block(
                    &problem.code.to_string(),
                    problem.code.title(),
                    &problem.location,
                    &problem.reason,
                )
            })
            .collect();
        let count = match self.problems.len() {
            0 => "no problems".to_owned(),
            1 => "1 problem".to_owned(),
            count => format!("{count} problems"),
        };
        format!("{blocks}{count}\n")
    }

    /// 0 when there are no problems, and 1 when there are any.
    pub(crate) fn exit_code(&self) -> u8 {
        u8::from(!self.problems.is_empty())
    }
}

/// One problem as text: the location starts at column 48, or two spaces after a longer title, and the reason sits under the title.
fn block(code: &str, title: &str, location: &Location, reason: &str) -> String {
    let head = format!("{code}  {title}");
    format!("{head:<45}  {location}\n         {reason}\n\n")
}

/// `fam` couldn't do what was asked. The message says what to do next.
#[derive(Debug)]
pub(crate) struct ToolError {
    message: String,
}

impl ToolError {
    pub(crate) fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
        }
    }

    /// Writes the error to `err` as one line, and returns the exit code even when the write fails.
    pub(crate) fn print(&self, err: &mut dyn Write) -> u8 {
        // Nowhere is left to report a failed write to stderr, and the exit code still says it failed.
        let _ = writeln!(err, "{self}");
        EXIT_CODE
    }
}

/// `fam: ` and the escaped message.
impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fam: {}", escape(&self.message))
    }
}

/// Writes every control character but tab as `\u{...}`.
fn escape(text: &str) -> String {
    let mut escaped = String::with_capacity(text.len());
    for c in text.chars() {
        if c.is_control() && c != '\t' {
            escaped.extend(c.escape_unicode());
        } else {
            escaped.push(c);
        }
    }
    escaped
}

#[cfg(test)]
impl Problem {
    pub(crate) fn code(&self) -> Code {
        self.code
    }

    pub(crate) fn position(&self) -> Option<Position> {
        self.location.position
    }
}

#[cfg(test)]
impl Position {
    pub(crate) fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}
