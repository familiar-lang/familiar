use std::fmt;
use std::io::{self, BufWriter, Write};

use serde::Serialize;
use serde_json::ser::{Formatter, Serializer};

#[cfg(test)]
mod tests;

const TOOL_ERROR_EXIT_CODE: u8 = 2;

const JSON_FORMAT_VERSION: u32 = 1;

pub(crate) const POSITION_ENCODING: &str = "utf-8";

/// The width of the margin left of a problem's reason and its rows.
const MARGIN: usize = 9;

const NAME_LIMIT: usize = 160;

const NAME_KEPT: usize = NAME_LIMIT - "...".len();

pub(crate) const BYTE_ORDER_MARK: &str = "\u{feff}";

/// The offset where a file's text starts, after a leading byte order mark, and the text from there.
pub(crate) fn after_byte_order_mark(bytes: &[u8]) -> (usize, &[u8]) {
    match bytes.strip_prefix(BYTE_ORDER_MARK.as_bytes()) {
        Some(text) => (BYTE_ORDER_MARK.len(), text),
        None => (0, bytes),
    }
}

/// The one table of problem codes. The discriminant is the code's number, and a number is never reused.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
#[cfg_attr(test, derive(strum::EnumIter))]
#[repr(u16)]
pub(crate) enum Code {
    NotUtf8 = 1,
    LanguageLine = 2,
    Link = 3,
    NotADeclaration = 4,
    Syntax = 5,
    Format = 6,
    TooLarge = 7,
    NameClash = 8,
    NameStyle = 9,
    ReservedWord = 10,
    UnknownName = 11,
    WrongType = 12,
    MissingReturn = 13,
    ArgumentCount = 14,
    UsedBeforeLet = 15,
    Reassigned = 16,
    HeaderLine = 17,
    PrivateName = 18,
    TestLines = 19,
    UnknownEscape = 20,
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
            Code::Link => "link",
            Code::NotADeclaration => "not a declaration",
            Code::Syntax => "syntax problem",
            Code::Format => "format problem",
            Code::TooLarge => "file too large",
            Code::NameClash => "name clash",
            Code::NameStyle => "name style",
            Code::ReservedWord => "reserved word",
            Code::UnknownName => "unknown name",
            Code::WrongType => "wrong type",
            Code::MissingReturn => "missing return",
            Code::ArgumentCount => "argument count",
            Code::UsedBeforeLet => "used before its let",
            Code::Reassigned => "reassigned",
            Code::HeaderLine => "header line",
            Code::PrivateName => "private name",
            Code::TestLines => "test lines",
            Code::UnknownEscape => "unknown escape",
            Code::UnhandledFailure => "unhandled failure",
        }
    }

    /// Whether a command that runs the project's code goes on with a problem of this code.
    fn is_format(self) -> bool {
        self == Code::Format
    }
}

/// `FAM` and the number in four digits, as in `FAM0031`.
impl fmt::Display for Code {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "FAM{:04}", *self as u16)
    }
}

/// The code as `Display` writes it, as in `FAM0031`.
impl Serialize for Code {
    fn serialize<S: serde::Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub(crate) struct Position {
    /// The line, counted from 1.
    #[cfg_attr(test, schemars(range(min = 1)))]
    line: usize,
    /// The column, counted from 1 in UTF-8 code units from the line's start.
    #[cfg_attr(test, schemars(range(min = 1)))]
    column: usize,
}

/// Found once, so that each position is a binary search.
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

    /// `offset` may be the file's length, which gives the file's end.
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

/// A place in the project: a file, and a line and column in it unless the whole file is meant.
// The derived order is the report's order: by the path's bytes, then by position, a whole file first.
#[derive(PartialEq, Eq, PartialOrd, Ord, Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[cfg_attr(
    test,
    schemars(extend("dependentRequired" = {"line": ["column"], "column": ["line"]}))
)]
pub(crate) struct Location {
    /// The file's path, relative to the project folder, with `/` between folders. It is project text and may hold control characters.
    #[cfg_attr(test, schemars(extend("sourceText" = true)))]
    path: String,
    #[serde(flatten)]
    position: Option<Position>,
}

impl Location {
    pub(crate) fn file(path: &str) -> Self {
        Self {
            path: path.to_owned(),
            position: None,
        }
    }

    pub(crate) fn of(path: &str, position: Position) -> Self {
        Self {
            path: path.to_owned(),
            position: Some(position),
        }
    }

    /// Column 1 of `line`, which counts from 1.
    pub(crate) fn line(path: &str, line: usize) -> Self {
        Self::of(path, Position { line, column: 1 })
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

/// What `fam` reports about the code.
#[derive(Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub(crate) struct Problem {
    /// The problem code, a fixed id such as `FAM0031`.
    #[cfg_attr(test, schemars(with = "String", regex(pattern = r"^FAM[0-9]{4}$")))]
    code: Code,
    /// A short phrase for the code, such as `language line`.
    title: &'static str,
    location: Location,
    /// Why this is a problem, in `fam`'s own words. In a problem with `names`, each `{0}` stands for the first of them, each `{1}` for the second, and so on. `fam` never writes one of these that stands for itself. Any other brace is a brace, and so is every brace in a problem without `names`.
    reason: String,
    /// The names in the code that `{0}`, `{1}` and so on in the reason stand for, in that order. They are project text and may hold control characters. A problem with none leaves this out. A name of more than 160 characters stands as its first 157 and `...`.
    #[serde(skip_serializing_if = "Vec::is_empty")]
    // `default` keeps the schema from requiring the field, here and on the two below, and writes no default.
    #[cfg_attr(test, schemars(default, length(min = 1), extend("sourceText" = true)))]
    names: Vec<String>,
    /// Another place the reason is about, such as the other declaration in a name clash.
    #[serde(skip_serializing_if = "Option::is_none")]
    // An `Option` alone lets the schema allow null, which `fam` never writes, so `with` gives the type, here and on `formatted`.
    #[cfg_attr(test, schemars(default, with = "Location"))]
    see: Option<Location>,
    /// For a format problem, the line as `fam fmt` would write it, without its line break or byte order mark. Empty when it would write a blank line there or none. It is project text and may hold control characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schemars(default, with = "String", extend("sourceText" = true)))]
    formatted: Option<String>,
}

impl Problem {
    /// `reason` is one line in `fam`'s own words and quotes no project text. It prints as it is, except that a name from `naming` takes the place of each `{0}`.
    pub(crate) fn new(code: Code, location: Location, reason: impl Into<String>) -> Self {
        Self {
            code,
            title: code.title(),
            location,
            reason: reason.into(),
            names: Vec::new(),
            see: None,
            formatted: None,
        }
    }

    /// Gives the name that each `{0}` in the reason stands for.
    /// It is a name that the project wrote and `fam` can't list, or one that stands where such a name would, as `Int` in the call `Int(1)`.
    /// Any other reserved word, header word, operator, built-in type or built-in function is `fam`'s own word, and stays in the reason.
    pub(crate) fn naming(self, name: &str) -> Self {
        Self {
            names: vec![cut(name)],
            ..self
        }
    }

    pub(crate) fn seeing(self, place: Location) -> Self {
        Self {
            see: Some(place),
            ..self
        }
    }

    /// `formatted` is the line as `fam fmt` would write it, without its line break or byte order mark.
    pub(crate) fn format(location: Location, formatted: &str) -> Self {
        Self {
            formatted: Some(formatted.to_owned()),
            ..Self::new(
                Code::Format,
                location,
                "Run `fam fmt`, which writes every file in the one format.",
            )
        }
    }

    #[cfg(any(test, fuzzing))]
    pub(crate) fn code(&self) -> Code {
        self.code
    }

    /// The reason as the text shows it, with the escaped name in it.
    pub(crate) fn words(&self) -> String {
        match self.names.first() {
            Some(name) => self.reason.replace("{0}", &escape(name)),
            None => self.reason.clone(),
        }
    }

    /// Adds the `fmt` row only for a formatted line that isn't empty.
    fn text(&self) -> String {
        let mut text = block(
            &self.code.to_string(),
            self.title,
            &self.location,
            &self.words(),
        );
        if let Some(place) = &self.see {
            text.push_str(&row("see", &place.to_string()));
        }
        if let Some(line) = self.formatted.as_deref().filter(|line| !line.is_empty()) {
            text.push_str(&row("fmt", &escape(line)));
        }
        text
    }
}

/// The problems one run of `fam check` found.
#[derive(Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub(crate) struct Report {
    /// The version of this format.
    #[cfg_attr(test, schemars(extend("const" = JSON_FORMAT_VERSION)))]
    format_version: u32,
    /// The unit a column counts, by LSP's name for it.
    #[cfg_attr(test, schemars(extend("const" = POSITION_ENCODING)))]
    position_encoding: &'static str,
    /// The problems, ordered by path, then line and column with a whole file first, then code. Two of one code at one place stand in the order they were found.
    problems: Vec<Problem>,
}

impl Report {
    /// Sorts the problems into the report's order.
    pub(crate) fn new(mut problems: Vec<Problem>) -> Self {
        problems.sort_by(|a, b| (&a.location, a.code).cmp(&(&b.location, b.code)));
        Self {
            format_version: JSON_FORMAT_VERSION,
            position_encoding: POSITION_ENCODING,
            problems,
        }
    }

    /// Each problem's text, then a count, or `no problems` when there are none.
    pub(crate) fn text(&self) -> String {
        let blocks: String = self.problems.iter().map(Problem::text).collect();
        let count = match self.problems.len() {
            0 => "no problems".to_owned(),
            count => counted(count, "problem"),
        };
        format!("{blocks}{count}\n")
    }

    pub(crate) fn problems(&self) -> &[Problem] {
        &self.problems
    }

    pub(crate) fn is_empty(&self) -> bool {
        self.problems.is_empty()
    }

    /// True for a report with no problem too.
    pub(crate) fn has_only_format_problems(&self) -> bool {
        self.problems.iter().all(|problem| problem.code.is_format())
    }

    pub(crate) fn exit_code(&self) -> u8 {
        u8::from(!self.is_empty())
    }
}

/// Writes `report` as one line, through a buffer, and flushes `out`.
/// The types of a report always serialize, so an error is a failed write.
pub(crate) fn write_json(out: &mut dyn Write, report: &impl Serialize) -> io::Result<()> {
    let mut out = BufWriter::new(out);
    report.serialize(&mut Serializer::with_formatter(&mut out, EscapeControls))?;
    out.write_all(b"\n")?;
    out.flush()
}

/// Escapes DEL and the C1 controls, which `serde_json` writes raw. It escapes the C0 controls itself, so no fragment holds one.
struct EscapeControls;

impl Formatter for EscapeControls {
    fn write_string_fragment<W: ?Sized + Write>(
        &mut self,
        writer: &mut W,
        fragment: &str,
    ) -> io::Result<()> {
        let mut rest = fragment;
        while let Some(control) = rest.chars().find(|c| c.is_control())
            && let Some((plain, after)) = rest.split_once(control)
        {
            write!(writer, "{plain}\\u{:04x}", u32::from(control))?;
            rest = after;
        }
        writer.write_all(rest.as_bytes())
    }
}

/// The location starts at column 48, or two spaces after a longer title, and the reason sits under the title.
fn block(code: &str, title: &str, location: &Location, reason: &str) -> String {
    let head = format!("{code}  {title}");
    format!("{head:<45}  {location}\n{:MARGIN$}{reason}\n\n", "")
}

/// Goes under a problem's reason, and ends in a blank line as the reason does.
fn row(name: &str, value: &str) -> String {
    format!("{name:<MARGIN$}{value}\n\n")
}

/// Reads at most one character past the limit, so a problem costs the same however long its name is.
fn cut(name: &str) -> String {
    if name.chars().nth(NAME_LIMIT).is_none() {
        return name.to_owned();
    }
    let kept: String = name.chars().take(NAME_KEPT).collect();
    format!("{kept}...")
}

/// Each word in backticks, with `last` before the last one, as in "`a`, `b` or `c`".
pub(crate) fn listed(words: &[&str], last: &str) -> String {
    match words {
        [] => String::new(),
        [only] => format!("`{only}`"),
        [rest @ .., end] => format!("`{}` {last} `{end}`", rest.join("`, `")),
    }
}

/// The count and what it counts, as in "1 argument" or "2 arguments".
pub(crate) fn counted(count: usize, thing: &str) -> String {
    let plural = if count == 1 { "" } else { "s" };
    format!("{count} {thing}{plural}")
}

/// The message says what to do next.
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

    /// Writes one line, and returns the exit code even when the write fails.
    pub(crate) fn print(&self, err: &mut dyn Write) -> u8 {
        // Nowhere is left to report a failed write to stderr, and the exit code still says it failed.
        let _ = writeln!(err, "{self}");
        TOOL_ERROR_EXIT_CODE
    }
}

/// `fam: ` and the escaped message.
impl fmt::Display for ToolError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "fam: {}", escape(&self.message))
    }
}

/// Writes every control character but tab as `\u{...}`.
pub(crate) fn escape(text: &str) -> String {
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
