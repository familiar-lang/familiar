use std::panic::catch_unwind;
use std::path::Path;

use crate::common::{fam, problems, project};

#[test]
fn each_case_gives_the_problems_it_expects_and_no_other() {
    let cases = cases();
    assert!(!cases.is_empty(), "no case in `tests/fam/cases/`");
    let mut failed = Vec::new();
    for (name, source) in &cases {
        if catch_unwind(|| check(name, source)).is_err() {
            failed.push(name);
        }
    }
    assert!(failed.is_empty(), "failed: {failed:?}");
}

/// Each file's name without `.fam`, and its text, in the order of the names.
#[expect(
    clippy::disallowed_methods,
    reason = "the test reads its own files, not a project's"
)]
fn cases() -> Vec<(String, String)> {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fam/cases");
    let mut cases: Vec<(String, String)> = std::fs::read_dir(folder)
        .unwrap()
        .map(|entry| {
            let path = entry.unwrap().path();
            let name = path.file_stem().unwrap().to_str().unwrap();
            (name.to_owned(), std::fs::read_to_string(&path).unwrap())
        })
        .collect();
    cases.sort_unstable();
    cases
}

fn check(name: &str, source: &str) {
    let marked = marks(name, source);
    let dir = project(&[("case.fam", source.as_bytes())]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!(run.stderr, "", "{name}");
    let json = fam(dir.path(), &["check", "--json"]);
    let report: serde_json::Value = serde_json::from_str(&json.stdout).unwrap();
    let mut reported: Vec<(u64, String)> = problems(&report)
        .into_iter()
        .map(|(code, _, line)| (line.unwrap(), code.to_owned()))
        .collect();
    reported.sort_unstable();
    assert_eq!(
        reported, marked,
        "{name}: reported on the left, marked on the right"
    );
    assert_eq!(run.code, i32::from(!marked.is_empty()), "{name}");
    let golden = with_columns(&run.stdout, &report);
    insta::assert_snapshot!(format!("case_{name}"), golden);
}

/// The line and the code of each problem that `source` marks, sorted.
/// A mark is read from the line's text, so it can stand in a string with no closing quote.
fn marks(name: &str, source: &str) -> Vec<(u64, String)> {
    let mut marks = Vec::new();
    for (number, line) in (1..).zip(source.lines()) {
        let Some((_, mark)) = line.split_once("// FAM") else {
            continue;
        };
        if !mark.starts_with(|c: char| c.is_ascii_digit()) {
            continue;
        }
        for digits in mark.split(" FAM") {
            assert!(
                digits.len() == 4 && digits.bytes().all(|b| b.is_ascii_digit()),
                "{name}, line {number}: a mark holds only codes, with one space between: {line}"
            );
            marks.push((number, format!("FAM{digits}")));
        }
    }
    marks.sort_unstable();
    marks
}

/// `stdout` with each problem's column after its line. `report` holds the same problems in the same order.
fn with_columns(stdout: &str, report: &serde_json::Value) -> String {
    let mut problems = report["problems"].as_array().unwrap().iter();
    let lines: Vec<String> = stdout
        .lines()
        .map(|line| {
            if line.starts_with("FAM") {
                let column = &problems.next().unwrap()["location"]["column"];
                format!("{line}:{column}")
            } else {
                line.to_owned()
            }
        })
        .collect();
    lines.join("\n")
}
