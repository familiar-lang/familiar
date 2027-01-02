//! The entry points of the fuzz targets, which only the fuzz build has.

use std::io;

use crate::checker::{self, Checked};
use crate::fmt::{self, properties};
use crate::problems::{self, Problem, Report};
use crate::syntax::{self, NodeKind, Parse, Start, declaration_start};
use crate::{cli, compiler, project};

const PATH: &str = "fuzz.fam";

/// The lines that the `check` target builds its sources from. Each entry parses, and the first one starts every source.
/// Each reaches code, or brings a mix of types, a form of `else` or a line break, that no other does. An entry of `RARE_LINES` moves here once `fam` reads it.
///
/// - An entry uses the names that the others declare, so that the checker knows most of them.
/// - A line that parses only with the one right after it shares its entry. Many entries break a line where the one format doesn't, so a checker that goes by the layout is found. A comment before such a break would keep it in the one format too.
/// - A `}` that starts an entry ends a block, and the entry is left out when no block is open. A `{` that ends an entry opens one. So no entry opens two, and no comment follows that `{` or ends in one.
/// - All that is open is closed before a declaration line, and at the end. So the entry of a function or a test ends in its `{`, below any header line. A declaration that holds no statements, such as a constant or a `data`, shares its entry with a function below it.
/// - An entry is left out when the declaration above can't hold its first line: a `given` or an `expect` in a function, and in a test anything but those, a `let`, a comment and a blank line.
///
/// Nothing fails when an entry breaks one of these rules. Fewer sources parse, or the target finds less.
const LINES: [&str; 35] = [
    "function f(a: Int, b: Bool) -> Int\n{",
    "function g(b:\nInt,\na: String) -> Bool\n{",
    "private function h(a: Date)\n{",
    "function k() {",
    "test \"a\" {",
    "test \"\\\\\"\n{",
    "if a\n{",
    "if a == b // c\n{",
    "if b { return a } else { return b }",
    "}",
    "}\nelse {",
    "} else {",
    "} else if a {",
    "let a = 1",
    "let b =\nf(a, b)",
    "let c = a <\n2",
    "let C_c = \"a\"",
    "let d = \"a\\\\\"",
    "a =\nb",
    "c = max(a, c)",
    "return",
    "return a",
    "return f(a == 2)",
    "return g(a,\nb)",
    "return h(b)",
    "return k()",
    "return a(b)",
    "return Int(a)",
    "return b >= true",
    "return d != \"b\"",
    "expect a",
    "expect f(a, b) ==\n1",
    "expect d == \"a\"",
    "// c",
    "",
];

/// Like `LINES`, for entries that give a problem from parsing. Nothing is closed before a declaration line that isn't the first of its entry, so it breaks off the declaration above it.
const RARE_LINES: [&str; 18] = [
    "private function h(a: Date)\naccess   public\n{",
    "private function h(a: Date)\nuses     Clock,\n{",
    "function k {",
    "function k(a: Int = 1)\n{",
    "test \"\\d\" {",
    "private test \"c\"\nuses     Clock\n{",
    "data D\n{",
    "if a",
    "if a && b {",
    "if a.match(b) {",
    "if match a { 1 => true, else => false } {",
    "for a in b {",
    "let c =",
    "let a = 1; return a",
    "given k() returns a",
    "expect f(a, b)\nfails NotFound",
    "return g(a,\nfunction k() {",
    "let c =\ntest \"d\" {",
];

/// Runs one file's bytes through all that `fam check` does with one source, from decoding to rendering.
///
/// # Panics
///
/// Only when the syntax tree isn't sound, the formatter finds a source with no problem from parsing that closes what it didn't open, or the report doesn't serialize.
pub fn source(bytes: &[u8]) {
    let mut problems = Vec::new();
    match project::decode(PATH, bytes) {
        Ok(text) => {
            let parse = cli::parse(PATH, text, &mut problems);
            problems.extend(checked(text, &parse).problems);
        }
        Err(problem) => problems.push(*problem),
    }
    let report = Report::new(problems);
    report.text();
    let written = problems::write_json(&mut io::sink(), &report);
    assert!(written.is_ok(), "the report doesn't serialize: {written:?}");
}

/// Checks the formatter's properties on the one of `SOURCES` the first byte picks, counting round, with the gaps the other bytes pick. No bytes checks nothing.
///
/// # Panics
///
/// Only when one of the properties fails.
pub fn format(bytes: &[u8]) {
    if let Some((&first, choices)) = bytes.split_first()
        && let Some(source) = properties::SOURCES.iter().cycle().nth(first.into())
    {
        properties::check(&properties::regapped(source, choices));
    }
}

/// Runs the checker on the source that the bytes build from whole lines, so that most short ones have no problem from parsing, and again on the text that `fam fmt` would write for it, unless that is over the limit on size.
/// When the source has no problem but its format, the compiler runs on each of its functions and tests alone, so a form that can't run yet in one hides nothing in the others.
///
/// # Panics
///
/// Only when `source` would, when the two texts don't give the same problems in the same order, or when the compiler finds a name or a call with no meaning or compiles a function that returns nothing.
/// Of two problems, only the codes and the words are compared, since formatting moves the places.
pub fn check(bytes: &[u8]) {
    let source = built(bytes);
    let parse = syntax::parse(PATH, &source);
    let before = checked(&source, &parse);
    if parse.problems.is_empty() && before.problems.is_empty() {
        for (root, declaration) in before.declarations.iter().enumerate() {
            let tree = &declaration.parse.tree;
            let returns_nothing = tree.kind(declaration.id) == NodeKind::Function
                && tree.child(declaration.id, NodeKind::ReturnType).is_none();
            let compiles = compiler::compile(&before.declarations, &[root]).is_ok();
            assert!(
                !(returns_nothing && compiles),
                "a function that returns nothing compiles\n\nThe source:\n{source}"
            );
        }
    }
    let Some(formatted) =
        fmt::rewrite(&source, &parse).filter(|text| !project::is_over_limit(text))
    else {
        return;
    };
    let parse = syntax::parse(PATH, &formatted);
    let mut after = checked(&formatted, &parse).problems;
    // The source has none from parsing, or it would have no formatted text.
    after.extend(parse.problems);
    let said = |problem: &Problem| (problem.code(), problem.words());
    assert_eq!(
        before.problems.iter().map(said).collect::<Vec<_>>(),
        after.iter().map(said).collect::<Vec<_>>(),
        "the problems of the source are on the left, and those of its formatted text on the right\n\nThe source:\n{source}\nIts formatted text:\n{formatted}"
    );
}

/// Checks `parse`, the parse of `text`, as a whole project. Asserts that its tree is sound.
fn checked<'a>(text: &str, parse: &'a Parse) -> Checked<'a> {
    parse.tree.check(text);
    checker::check(std::slice::from_ref(parse), true)
}

/// The source that `bytes` pick, as `LINES` says.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "each entry opens at most one `{`, and one that closes a `{` is left out unless two are open"
)]
fn built(bytes: &[u8]) -> String {
    // Each of `RARE_LINES` has one byte value, so most short sources hold none. It is never 0 or 255, which libFuzzer inserts often.
    let entries = LINES.iter().chain(&RARE_LINES).chain(LINES.iter().cycle());
    let picked = bytes
        .iter()
        .filter_map(|&byte| entries.clone().nth(byte.into()));
    let is_declaration = |line: &&str| declaration_start(line) == Start::DeclarationLine;
    let mut source = String::new();
    let mut open = 0;
    let mut in_test = false;
    for entry in LINES.iter().take(1).chain(picked) {
        let first_line = entry.lines().next().unwrap_or_default();
        let first_word = first_line.split(' ').next().unwrap_or_default();
        let in_either = matches!(first_word, "let" | "//" | "");
        let only_in_a_test = matches!(first_word, "given" | "expect");
        if is_declaration(&first_line) {
            source.push_str(&"}\n".repeat(open));
        } else if !in_either && only_in_a_test != in_test {
            continue;
        }
        if let Some(line) = entry.lines().rfind(is_declaration) {
            open = 0;
            in_test = line.split(' ').any(|word| word == "test");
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
