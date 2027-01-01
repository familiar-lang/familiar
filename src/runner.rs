use crate::machine::{self, Cause, Failure, Operator, Program, Test, Value};
use crate::problems::{Location, counted, escape};

/// Keeps the values of a failed comparison, and not the lines that show them, which may be far longer than the source.
pub(crate) struct TestResult<'a> {
    test: &'a Test,
    failure: Option<Failure<'a>>,
}

/// `test` is one of `program`'s.
pub(crate) fn run<'a>(program: &'a Program, test: &'a Test) -> TestResult<'a> {
    TestResult {
        test,
        failure: machine::run(program, test),
    }
}

impl TestResult<'_> {
    pub(crate) fn passed(&self) -> bool {
        self.failure.is_none()
    }

    /// The test's line, and below it why the test failed.
    pub(crate) fn text(&self) -> String {
        let result = if self.passed() { "pass" } else { "fail" };
        let place = Location::of(&self.test.code.path, self.test.position);
        let name = escape(&self.test.name);
        let failure = self.failure.as_ref().map_or_default(failure_text);
        format!("{result}  {place}  {name}\n{failure}")
    }
}

fn failure_text(failure: &Failure) -> String {
    let place = Location::of(failure.path, failure.position);
    let reason = match &failure.cause {
        Cause::False => "The condition is `false`.".to_owned(),
        Cause::Compared {
            operator,
            left,
            right,
        } => {
            let (reason, left_name, right_name) = match operator {
                Operator::Equal => ("The two sides differ.", "actual", "expected"),
                Operator::NotEqual => ("The two sides are equal.", "left", "right"),
            };
            let (left, right) = (as_code(left), as_code(right));
            format!("{reason}\n      {left_name:<8}  {left}\n      {right_name:<8}  {right}")
        }
        Cause::Fault(reason) => format!("Fault: {reason}"),
    };
    format!("      {place}  {reason}\n")
}

/// The value as code writes it, with its control characters escaped.
fn as_code(value: &Value) -> String {
    match value {
        Value::Bool(value) => value.to_string(),
        Value::String(text) => {
            let text = text.replace('\\', r"\\").replace('"', r#"\""#);
            format!("\"{}\"", escape(&text))
        }
    }
}

/// The lines below the tests. `chosen_from` is the number of tests in the project when a text chose among them, and `None` on a full run.
pub(crate) fn summary(results: &[TestResult], chosen_from: Option<usize>) -> String {
    let passed = results.iter().filter(|result| result.passed()).count();
    let failed = results.iter().filter(|result| !result.passed()).count();
    let ended = format!("{passed} passed, {failed} failed");
    if let Some(all) = chosen_from {
        return format!("\n{} of {}: {ended}\n", results.len(), counted(all, "test"));
    }
    let count = if results.is_empty() {
        "no tests".to_owned()
    } else {
        format!("\n{}: {ended}", counted(results.len(), "test"))
    };
    format!(
        "{count}\ncaller refusals: 0 of 0 covered, 0 on routes and 0 in caller functions\nchecks of the caller: 0 of 0 make a difference\n"
    )
}
