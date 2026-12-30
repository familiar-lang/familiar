use strum::IntoEnumIterator;
use tempfile::TempDir;

use crate::cli;
use crate::fmt::properties;
use crate::problems::Code;
use crate::tests::files::{FILE_LIMIT, FORMATTED, calling_private, link_file, project};
use crate::tests::language_line;

/// Builds the example's project, or gives `None` when it needs a file link that can't be made.
type Build = fn() -> Option<TempDir>;

#[derive(Clone, Copy, Debug, PartialEq, strum::EnumIter)]
enum Kind {
    Example,
    Corrected,
}

impl Kind {
    fn of(self, code: Code) -> Option<Build> {
        match self {
            Kind::Example => example(code),
            Kind::Corrected => corrected(code),
        }
    }
}

/// A project that triggers only `code`, or `None` while the example is owed.
fn example(code: Code) -> Option<Build> {
    match code {
        Code::NotUtf8 => Some(|| {
            let bytes = [language_line().as_bytes(), b"\n\xff\n"].concat();
            Some(project(&[("fam.project", &bytes)]))
        }),
        Code::LanguageLine => Some(|| {
            let text = format!("{}.0\n", language_line());
            Some(project(&[("fam.project", text.as_bytes())]))
        }),
        Code::Link => Some(|| {
            let dir = project(&[]);
            link_file(&dir.path().join("gone"), &dir.path().join("hello.fam")).then_some(dir)
        }),
        Code::NotADeclaration => Some(|| {
            let text = format!("say hello\n\n{FORMATTED}");
            Some(project(&[("hello.fam", text.as_bytes())]))
        }),
        Code::Syntax => Some(|| Some(edited("hello()", "hello("))),
        Code::Format => Some(|| Some(edited("String\n{", "String {"))),
        Code::TooLarge => Some(|| Some(project(&[("big.fam", &vec![b'\n'; FILE_LIMIT + 1])]))),
        Code::NameClash => Some(|| {
            let text = FORMATTED.as_bytes();
            Some(project(&[("a.fam", text), ("b.fam", text)]))
        }),
        Code::NameStyle => Some(|| Some(edited("hello()", "say_hello()"))),
        Code::ReservedWord => Some(|| Some(edited("hello()", "match()"))),
        Code::UnknownName => Some(|| Some(edited("-> String", "-> Text"))),
        Code::WrongType => Some(|| Some(edited("-> String", "-> Int"))),
        Code::MissingReturn => Some(|| Some(edited("{\n    return \"Hello, world!\"\n}", "{}"))),
        Code::ArgumentCount => Some(|| Some(returning("hello(1)"))),
        Code::UsedBeforeLet => Some(|| Some(starting("let text = name", "let name = 1"))),
        Code::Reassigned => Some(|| Some(starting("let name = 1", "name = 2"))),
        Code::HeaderLine => Some(|| Some(edited("String\n{", "String\naccess   public\n{"))),
        Code::PrivateName => Some(|| Some(calling_private("greetings/other.fam"))),
        Code::TestLines => Some(|| Some(testing("hello", "let    text = 1"))),
        Code::UnknownEscape => Some(|| Some(testing(r"\hello", "expect true"))),
        Code::UnhandledFailure => None,
    }
}

/// A project of `FORMATTED` alone, with `from` replaced by `to`.
fn edited(from: &str, to: &str) -> TempDir {
    let text = FORMATTED.replace(from, to);
    project(&[("hello.fam", text.as_bytes())])
}

/// A project of `FORMATTED` alone, with two statements above its `return`.
fn starting(first: &str, second: &str) -> TempDir {
    edited(
        "    return",
        &format!("    {first}\n    {second}\n    return"),
    )
}

/// A project of `FORMATTED`, with a second function that returns `call`.
fn returning(call: &str) -> TempDir {
    let text = format!("{FORMATTED}\nfunction greet() -> String\n{{\n    return {call}\n}}\n");
    project(&[("hello.fam", text.as_bytes())])
}

/// A project of one test, with `line` alone in it.
fn testing(name: &str, line: &str) -> TempDir {
    let text = format!("test     \"{name}\" {{\n    {line}\n}}\n");
    project(&[("hello.fam", text.as_bytes())])
}

/// A project that triggers nothing, or `None` while the corrected example is owed.
fn corrected(code: Code) -> Option<Build> {
    match code {
        Code::NotUtf8 => Some(|| {
            let text = format!("{}\n\n", language_line());
            Some(project(&[("fam.project", text.as_bytes())]))
        }),
        Code::LanguageLine => Some(|| Some(project(&[]))),
        Code::Link => Some(|| Some(project(&[("hello.fam", b"// Says hello.\n")]))),
        Code::NotADeclaration
        | Code::Syntax
        | Code::Format
        | Code::NameStyle
        | Code::ReservedWord
        | Code::UnknownName
        | Code::WrongType
        | Code::MissingReturn
        | Code::HeaderLine => Some(|| Some(project(&[("hello.fam", FORMATTED.as_bytes())]))),
        Code::TooLarge => Some(|| Some(project(&[("big.fam", b"// Small.\n")]))),
        Code::NameClash => Some(|| {
            let goodbye = FORMATTED.replace("hello()", "goodbye()");
            Some(project(&[
                ("a.fam", FORMATTED.as_bytes()),
                ("b.fam", goodbye.as_bytes()),
            ]))
        }),
        Code::ArgumentCount => Some(|| Some(returning("hello()"))),
        Code::UsedBeforeLet => Some(|| Some(starting("let name = 1", "let text = name"))),
        Code::Reassigned => Some(|| Some(starting("let name = 1", "let other = 2"))),
        Code::PrivateName => Some(|| Some(calling_private("shop/other.fam"))),
        Code::TestLines | Code::UnknownEscape => Some(|| Some(testing("hello", "expect true"))),
        Code::UnhandledFailure => None,
    }
}

fn reported_codes(dir: &TempDir) -> Vec<Code> {
    let report = cli::check(dir.path()).unwrap();
    report.problems.iter().map(|problem| problem.code).collect()
}

#[test]
fn each_example_triggers_its_code_and_nothing_else() {
    for code in Code::iter() {
        if let Some(build) = example(code) {
            let Some(dir) = build() else { continue };
            assert_eq!(reported_codes(&dir), [code], "{code}'s example");
        }
    }
}

#[test]
fn each_corrected_example_triggers_nothing() {
    for code in Code::iter() {
        if let Some(build) = corrected(code) {
            let Some(dir) = build() else { continue };
            let codes = reported_codes(&dir);
            assert!(
                codes.is_empty(),
                "{code}'s corrected example gave {codes:?}"
            );
        }
    }
}

#[test]
fn each_example_keeps_the_formatters_properties() {
    for code in Code::iter() {
        for kind in Kind::iter() {
            let Some(build) = kind.of(code) else { continue };
            let Some(dir) = build() else { continue };
            for source in crate::project::read(dir.path()).unwrap().sources {
                let parses = properties::check(source.text());
                assert!(
                    parses || kind == Kind::Example,
                    "{code}'s corrected example has a problem from parsing in {}",
                    source.path()
                );
            }
        }
    }
}
