use strum::IntoEnumIterator;
use tempfile::TempDir;

use crate::cli;
use crate::fmt::properties;
use crate::problems::Code;
use crate::tests::{FILE_LIMIT, HELLO, language_line, link_file, project};

/// A stage, as its major and minor numbers.
type Stage = (u32, u32);

#[derive(Clone, Copy, Debug, PartialEq, strum::EnumIter)]
enum Kind {
    Example,
    Corrected,
}

impl Kind {
    /// The word for the kind in `examples-owed.txt`.
    fn word(self) -> &'static str {
        match self {
            Kind::Example => "example",
            Kind::Corrected => "corrected",
        }
    }

    fn of(self, code: Code) -> Option<fn() -> TempDir> {
        match self {
            Kind::Example => example(code),
            Kind::Corrected => corrected(code),
        }
    }
}

/// A project that triggers only `code`, or `None` while the example is owed.
fn example(code: Code) -> Option<fn() -> TempDir> {
    match code {
        Code::NotUtf8 => Some(|| {
            let bytes = [language_line().as_bytes(), b"\n\xff\n"].concat();
            project(&[("fam.project", &bytes)])
        }),
        Code::LanguageLine => Some(|| {
            let text = format!("{}.0\n", language_line());
            project(&[("fam.project", text.as_bytes())])
        }),
        Code::LinkedSource => Some(|| {
            let dir = project(&[]);
            link_file(&dir.path().join("gone"), &dir.path().join("hello.fam"));
            dir
        }),
        Code::NotADeclaration => Some(|| {
            let text = format!("say hello\n\n{HELLO}");
            project(&[("hello.fam", text.as_bytes())])
        }),
        Code::Syntax => Some(|| {
            let text = HELLO.replace("hello()", "hello(");
            project(&[("hello.fam", text.as_bytes())])
        }),
        Code::Format => Some(|| {
            let text = HELLO.replace("String\n{", "String {");
            project(&[("hello.fam", text.as_bytes())])
        }),
        Code::TooLarge => Some(|| project(&[("big.fam", &vec![b'\n'; FILE_LIMIT + 1])])),
        Code::UnhandledFailure => None,
    }
}

/// `code`'s example corrected, a project that triggers nothing, or `None` while it is owed.
fn corrected(code: Code) -> Option<fn() -> TempDir> {
    match code {
        Code::NotUtf8 => Some(|| {
            let text = format!("{}\n\n", language_line());
            project(&[("fam.project", text.as_bytes())])
        }),
        Code::LanguageLine => Some(|| project(&[])),
        Code::LinkedSource => Some(|| project(&[("hello.fam", b"// Says hello.\n")])),
        Code::NotADeclaration | Code::Syntax | Code::Format => {
            Some(|| project(&[("hello.fam", HELLO.as_bytes())]))
        }
        Code::TooLarge => Some(|| project(&[("big.fam", b"// Small.\n")])),
        Code::UnhandledFailure => None,
    }
}

/// The codes `fam check` reports on the project `build` makes.
fn codes(build: fn() -> TempDir) -> Vec<Code> {
    let dir = build();
    let report = cli::check(dir.path()).unwrap();
    report.problems.iter().map(|problem| problem.code).collect()
}

/// What `examples-owed.txt` holds: the stage being built, and each owed example as its code, kind and stage.
struct Owed {
    stage: Stage,
    examples: Vec<(&'static str, Kind, Stage)>,
}

/// The owed file, parsed. Panics on a line that isn't in its form.
fn owed() -> Owed {
    let mut lines = include_str!("../examples-owed.txt").lines();
    let first = lines.next().unwrap_or_default();
    let stage = first
        .strip_prefix("stage ")
        .and_then(stage)
        .unwrap_or_else(|| panic!("the first line must be `stage M.NN`, not {first:?}"));
    let examples = lines
        .map(|line| {
            owed_line(line).unwrap_or_else(|| {
                panic!("an owed line must be `FAMnnnn example M.NN` or `FAMnnnn corrected M.NN`, not {line:?}")
            })
        })
        .collect();
    Owed { stage, examples }
}

fn owed_line(line: &str) -> Option<(&str, Kind, Stage)> {
    let mut words = line.split(' ');
    let (code, kind, owed_by) = (words.next()?, words.next()?, words.next()?);
    let number = code.strip_prefix("FAM")?;
    if words.next().is_some() || number.len() != 4 || !digits(number) {
        return None;
    }
    let kind = Kind::iter().find(|known| known.word() == kind)?;
    Some((code, kind, stage(owed_by)?))
}

/// A stage written `MAJOR.MINOR` with a two-digit minor, as in `1.01`.
fn stage(text: &str) -> Option<Stage> {
    let (major, minor) = text.split_once('.')?;
    if !digits(major) || minor.len() != 2 || !digits(minor) {
        return None;
    }
    Some((major.parse().ok()?, minor.parse().ok()?))
}

/// A stage as the sequence writes it.
fn written((major, minor): Stage) -> String {
    format!("{major}.{minor:02}")
}

fn digits(text: &str) -> bool {
    !text.is_empty() && text.bytes().all(|byte| byte.is_ascii_digit())
}

#[test]
fn every_code_has_its_examples_or_owes_them() {
    let owed = owed();
    for code in Code::iter() {
        for kind in Kind::iter() {
            let is_owed = owed.examples.iter().any(|&(owed_code, owed_kind, _)| {
                owed_code == code.to_string() && owed_kind == kind
            });
            assert_ne!(
                kind.of(code).is_some(),
                is_owed,
                "{code} needs exactly one of its {} and an owed line for it",
                kind.word()
            );
        }
    }
}

#[test]
fn each_example_triggers_its_code_and_nothing_else() {
    for code in Code::iter() {
        if let Some(build) = example(code) {
            assert_eq!(codes(build), [code], "{code}'s example");
        }
    }
}

#[test]
fn each_corrected_example_triggers_nothing() {
    for code in Code::iter() {
        if let Some(build) = corrected(code) {
            let codes = codes(build);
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
            let dir = build();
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

#[test]
fn no_example_is_owed_past_its_stage() {
    let owed = owed();
    for (code, kind, stage) in owed.examples {
        assert!(
            stage >= owed.stage,
            "{code} {} is owed by stage {}, before the stage being built, {}",
            kind.word(),
            written(stage),
            written(owed.stage)
        );
    }
}

#[test]
fn the_owed_list_names_known_codes_once() {
    let owed = owed();
    let mut seen = Vec::new();
    for (code, kind, _) in owed.examples {
        assert!(
            Code::iter().any(|known| known.to_string() == code),
            "{code} isn't a problem code"
        );
        assert!(
            !seen.contains(&(code, kind)),
            "{code} {} is owed twice",
            kind.word()
        );
        seen.push((code, kind));
    }
}
