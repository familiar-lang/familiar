use serde_json::{Value, json};

use super::{TestFailure, TestReport, TestResult};
use crate::machine::{self, Cause, Failure, Operator};
use crate::problems::{Code, Location, Problem, Report, write_json};
use crate::tests::{at, schema};

const SCHEMA_FILE: &str = include_str!("../../schemas/test.schema.json");

/// What `--json` prints, parsed.
fn report(problems: Vec<Problem>, tests: Option<&[TestResult]>) -> Value {
    let mut out = Vec::new();
    write_json(&mut out, &TestReport::new(&Report::new(problems), tests)).unwrap();
    serde_json::from_slice(&out).unwrap()
}

/// A test that passes when there is no `cause`.
fn result(cause: Option<Cause<'static>>) -> TestResult<'static> {
    let failure = cause.map(|cause| {
        TestFailure::new(Failure {
            path: "a.fam",
            position: at(2, 5),
            cause,
        })
    });
    TestResult {
        name: "a",
        location: ("a.fam", at(1, 10)),
        failure,
    }
}

fn compared(operator: Operator) -> Cause<'static> {
    Cause::Compared {
        operator,
        left: machine::Value::String("a"),
        right: machine::Value::Bool(true),
    }
}

#[test]
fn the_schema_file_matches_the_report() {
    schema::assert_matches::<TestReport>("test", SCHEMA_FILE);
}

/// Each report type has its own copy of these words, and both print the problems of one `Report`.
#[test]
fn the_two_schemas_say_the_same_of_the_problems() {
    let [check, test] =
        [include_str!("../../schemas/check.schema.json"), SCHEMA_FILE].map(|file| {
            let schema: Value = serde_json::from_str(file).unwrap();
            let fields = schema["properties"].as_object().unwrap();
            ["positionEncoding", "problems"].map(|field| fields[field].clone())
        });
    assert_eq!(check, test);
}

#[test]
fn json_output_matches_the_schema() {
    let validator = schema::validator(SCHEMA_FILE);
    let ran = report(
        Vec::new(),
        Some(&[
            result(None),
            result(Some(Cause::False)),
            result(Some(compared(Operator::Equal))),
            result(Some(compared(Operator::NotEqual))),
            result(Some(Cause::Fault("The reason.".to_owned()))),
        ]),
    );
    let problem = Problem::new(Code::Syntax, Location::line("a.fam", 1), "The reason.");
    let stopped = report(vec![problem], None);
    let mut later = ran.clone();
    later["tests"][4]["failure"]["kind"] = json!("a later kind");
    for object in ["", "/tests/0", "/tests/4/failure"] {
        later.pointer_mut(object).unwrap()["later"] = json!(1);
    }
    for json in [&ran, &stopped, &later] {
        let result = validator.validate(json);
        assert!(result.is_ok(), "{json}: {result:?}");
    }

    for (object, field, value) in [
        ("", "formatVersion", json!(2)),
        ("", "positionEncoding", json!("utf-16")),
        ("", "tests", Value::Null),
        ("/tests/1", "failure", Value::Null),
        ("/tests/2/failure", "actual", Value::Null),
        ("/tests/2/failure", "expected", Value::Null),
        ("/tests/3/failure", "left", Value::Null),
        ("/tests/3/failure", "right", Value::Null),
    ] {
        let mut wrong = ran.clone();
        wrong.pointer_mut(object).unwrap()[field] = value;
        assert!(!validator.is_valid(&wrong), "{wrong}");
    }
}

#[test]
fn the_schema_marks_project_text() {
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    for (object, field) in [
        ("TestResult", "name"),
        ("TestFailure", "actual"),
        ("TestFailure", "expected"),
        ("TestFailure", "left"),
        ("TestFailure", "right"),
    ] {
        let field = &schema["$defs"][object]["properties"][field];
        assert_eq!(field["sourceText"], true, "{field}");
    }
}
