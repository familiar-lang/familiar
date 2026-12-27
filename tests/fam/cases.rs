use std::collections::BTreeSet;
use std::fmt::Write;
use std::panic::catch_unwind;
use std::path::Path;

use crate::common::{fam, problems};
use crate::files::project;

#[test]
fn each_case_gives_the_problems_it_expects_and_no_other() {
    let cases = cases();
    assert!(!cases.is_empty(), "no case in `tests/fam/cases/`");
    let mut failed = Vec::new();
    for (name, source) in &cases {
        if catch_unwind(|| check(name, source)).is_err() {
            eprintln!("in `{name}`");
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
            let source = std::fs::read_to_string(&path)
                .unwrap_or_else(|error| panic!("{}: {error}", path.display()));
            (name.to_owned(), source)
        })
        .collect();
    cases.sort_unstable();
    cases
}

fn check(name: &str, source: &str) {
    let marked = marks(source);
    let dir = project(&[("case.fam", source.as_bytes())]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!(run.stderr, "", "stderr");
    let report = fam(dir.path(), &["check", "--json"]).report();
    for problem in report["problems"].as_array().unwrap() {
        assert_names_fill_the_reason(problem);
    }
    let reported: Vec<(u64, String)> = problems(&report)
        .into_iter()
        .map(|(code, _, line)| (line.unwrap(), code.to_owned()))
        .collect();
    let (unmarked, unreported) = (beyond(&reported, &marked), beyond(&marked, &reported));
    assert!(
        unmarked.is_empty() && unreported.is_empty(),
        "reported and not marked: {unmarked:?}\nmarked and not reported: {unreported:?}"
    );
    assert_eq!(run.code, i32::from(!marked.is_empty()), "exit code");
    let golden = with_columns(&run.stdout, &report);
    insta::assert_snapshot!(format!("case_{name}"), golden);
}

/// What `pairs` holds beyond `others`. Two alike count as two.
fn beyond(pairs: &[(u64, String)], others: &[(u64, String)]) -> Vec<(u64, String)> {
    let mut left = pairs.to_vec();
    for other in others {
        if let Some(index) = left.iter().position(|pair| pair == other) {
            left.remove(index);
        }
    }
    left
}

/// The line and the code of each problem that `source` marks.
fn marks(source: &str) -> Vec<(u64, String)> {
    let mut marks = Vec::new();
    for (number, line) in (1..).zip(source.lines()) {
        let codes: Vec<&str> = line
            .split(|c: char| !c.is_ascii_alphanumeric())
            .filter(|word| word.starts_with("FAM"))
            .collect();
        assert!(
            codes.is_empty() || line.ends_with(&format!("// {}", codes.join(" "))),
            "line {number}: a code stands only in a mark that ends its line, as in `// FAM0005 FAM0005`: {line:?}"
        );
        marks.extend(codes.into_iter().map(|code| (number, code.to_owned())));
    }
    marks
}

/// Each name has its number in braces in the reason, `{0}` for the first, and each number in braces has its name.
fn assert_names_fill_the_reason(problem: &serde_json::Value) {
    let names = problem["names"].as_array().map_or(0, Vec::len);
    let reason = problem["reason"].as_str().unwrap();
    let holes: BTreeSet<usize> = reason
        .split('{')
        .skip(1)
        .filter_map(|after| after.split_once('}')?.0.parse().ok())
        .collect();
    assert_eq!(holes, (0..names).collect(), "{problem}");
}

/// `stdout` with the column after the line of each problem and of each `see` row. `report` holds the same problems in the same order.
fn with_columns(stdout: &str, report: &serde_json::Value) -> String {
    let mut columns = report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .flat_map(|problem| [&problem["location"], &problem["see"]])
        .filter_map(|place| place.get("column"));
    let mut golden = String::new();
    for line in stdout.lines() {
        golden.push_str(line);
        if line.starts_with("FAM") || line.starts_with("see") {
            write!(golden, ":{}", columns.next().unwrap()).unwrap();
        }
        golden.push('\n');
    }
    golden
}
