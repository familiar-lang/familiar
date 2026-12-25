//! The entry points of the fuzz targets, which only the fuzz build has.

use crate::fmt::{self, properties};
use crate::problems::{Problem, Report};
use crate::syntax::{self, Parse, Start, declaration_start};
use crate::{checker, project};

const PATH: &str = "fuzz.fam";

/// The lines that the `check` target builds its sources from. Each entry parses, and the first one starts every source.
/// A byte picks the entry at its place, with `RARE_LINES` after these. A byte past both lists counts round these alone.
///
/// - Lines that parse only together are one entry. Some break a line where the one format doesn't, so a checker that goes by the layout is found.
/// - A declaration's entry ends in its `{`, below any header line. All that is open is closed before a declaration line, and at the end.
/// - An entry that starts with `}` ends a block, never a declaration, and is left out when no block is open. One that ends in `{` opens one.
/// - No comment follows a block's `{` or ends in one. That mistake fails nothing. It only makes fewer sources parse.
const LINES: [&str; 28] = [
    "function f(a: Int, b: Bool) -> Int\n{",
    "function g(b: Int, a: String) -> Bool\n{",
    "private function h(a: Date)\n{",
    "function k()\n{",
    "if a {",
    "if a == b // c\n{",
    "if b { return a } else { return b }",
    "}",
    "}\nelse {",
    "} else {",
    "} else if a {",
    "let a = 1",
    "let b =\nf(a, b)",
    "let c = a < 2",
    "let C_c = \"a\"",
    "a = b",
    "c = max(a, c)",
    "return",
    "return a",
    "return f(a)",
    "return g(a, b)",
    "return h(b)",
    "return k()",
    "return a(b)",
    "return Int(a)",
    "return b >= true",
    "// c",
    "",
];

/// Like `LINES`, for entries that give a problem from parsing. One moves to `LINES` once `fam` reads it.
/// Each has one byte value, so most short sources hold none of them. That value is never 255, which libFuzzer inserts often.
const RARE_LINES: [&str; 11] = [
    "private function h(a: Date)\naccess   public\n{",
    "private function h(a: Date)\nuses     Clock,\n{",
    "function k {",
    "data D\n{",
    "if a",
    "if a && b {",
    "if a.match(b) {",
    "if match a { 1 => true, else => false } {",
    "for a in b {",
    "let c =",
    "let a = 1; return a",
];

/// Runs one file's bytes through decoding, parsing, the format check, the checker and rendering, as `fam check` does.
///
/// # Panics
///
/// Only when `Tree::check` fails, or the formatter finds a source with no problem from parsing that closes what it didn't open.
pub fn source(bytes: &[u8]) {
    let problems = match project::decode(PATH, bytes) {
        Ok(text) => {
            let (parse, mut problems) = checked(text);
            problems.extend(fmt::check(text, &parse));
            problems.extend(parse.problems);
            problems
        }
        Err(problem) => vec![*problem],
    };
    let report = Report::new(problems);
    report.text();
    report.json();
}

/// Checks the formatter's properties on the one of `SOURCES` the first byte picks, counting round, with the gaps the other bytes pick. No bytes checks nothing.
///
/// # Panics
///
/// Only when one of the properties fails.
#[expect(
    clippy::indexing_slicing,
    clippy::arithmetic_side_effects,
    reason = "`SOURCES` isn't empty"
)]
pub fn format(bytes: &[u8]) {
    let Some((&first, choices)) = bytes.split_first() else {
        return;
    };
    let source = properties::SOURCES[usize::from(first) % properties::SOURCES.len()];
    properties::check(&properties::regapped(source, choices));
}

/// Runs the checker on the source that the bytes build from whole lines, and again on its formatted text, unless that is over the limit on size.
///
/// # Panics
///
/// Only when `source` would, or when the formatted text has a problem from parsing or other problems from checking than the source.
pub fn check(bytes: &[u8]) {
    let source = built(bytes);
    let (parse, before) = checked(&source);
    let Some(formatted) =
        fmt::format(&parse).filter(|text| project::byte_len(text) <= project::FILE_LIMIT)
    else {
        return;
    };
    let (parse, after) = checked(&formatted);
    let texts = || format!("The source:\n{source}\nIts formatted text:\n{formatted}");
    assert!(
        parse.problems.is_empty(),
        "the formatted text has a problem from parsing\n\n{}\n{}",
        texts(),
        Report::new(parse.problems).text()
    );
    let said = |problem: &Problem| (problem.code(), problem.words());
    for place in 0..before.len().max(after.len()) {
        assert_eq!(
            before.get(place).map(said),
            after.get(place).map(said),
            "checking the source finds the problem on the left, and checking its formatted text the one on the right\n\n{}",
            texts()
        );
    }
}

/// The parse and the problems from checking it as a whole project. Asserts that the tree is sound.
fn checked(text: &str) -> (Parse, Vec<Problem>) {
    let parse = syntax::parse(PATH, text);
    parse.tree.check(text);
    let problems = checker::check(std::slice::from_ref(&parse), true);
    (parse, problems)
}

/// The source that `bytes` pick, as `LINES` says.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "each entry opens at most one `{`, and one that closes a `{` is left out unless two are open"
)]
fn built(bytes: &[u8]) -> String {
    let entries = LINES.iter().chain(&RARE_LINES).chain(LINES.iter().cycle());
    let picked = bytes
        .iter()
        .filter_map(|&byte| entries.clone().nth(byte.into()));
    let mut source = String::new();
    let mut open = 0;
    for entry in LINES.iter().take(1).chain(picked) {
        let start = entry.lines().next().map(declaration_start);
        if start == Some(Start::DeclarationLine) {
            source.push_str(&"}\n".repeat(open));
            open = 0;
        }
        if entry.starts_with('}') {
            // The outermost `{` is the declaration's own.
            if open <= 1 {
                continue;
            }
            open -= 1;
        }
        source.push_str(entry);
        source.push('\n');
        if entry.ends_with('{') {
            open += 1;
        }
    }
    source.push_str(&"}\n".repeat(open));
    source
}
