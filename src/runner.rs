use std::fmt::{self, Write as _};

use serde::{Serialize, Serializer};

use crate::machine::{self, Cause, Failure, Operator, Program, Test, Value};
use crate::problems::{Location, POSITION_ENCODING, Problem, Report, counted, escape};

#[cfg(test)]
mod tests;

const JSON_FORMAT_VERSION: u32 = 1;

/// The problems and the tests of one run of `fam test`.
#[derive(Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
#[serde(rename_all = "camelCase")]
pub(crate) struct TestReport<'a> {
    /// The version of this format.
    #[cfg_attr(test, schemars(extend("const" = JSON_FORMAT_VERSION)))]
    format_version: u32,
    /// The unit a column counts, by LSP's name for it.
    #[cfg_attr(test, schemars(extend("const" = POSITION_ENCODING)))]
    position_encoding: &'static str,
    /// The problems, as `fam check --json` gives them.
    problems: &'a [Problem],
    /// Every test that ran, in the order they ran. It is left out when a problem stopped the tests. When it is empty, no test ran, and the run failed.
    #[serde(skip_serializing_if = "Option::is_none")]
    // As on `see` and `formatted` of a problem, `default` and `with` keep the schema from requiring the field and from allowing null, here and on each below.
    #[cfg_attr(test, schemars(default, with = "Vec<TestResult>"))]
    tests: Option<&'a [TestResult<'a>]>,
}

impl<'a> TestReport<'a> {
    /// `tests` is `None` when a problem stopped them.
    pub(crate) fn new(report: &'a Report, tests: Option<&'a [TestResult<'a>]>) -> Self {
        Self {
            format_version: JSON_FORMAT_VERSION,
            position_encoding: POSITION_ENCODING,
            problems: report.problems(),
            tests,
        }
    }
}

/// How a test ended.
#[derive(Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
pub(crate) struct TestResult<'a> {
    /// The test's name. It is project text and may hold control characters.
    #[cfg_attr(test, schemars(extend("sourceText" = true)))]
    name: &'a str,
    /// Where the test's name stands.
    location: Location,
    /// Why the test failed. It is left out when the test passed.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schemars(default, with = "TestFailure"))]
    failure: Option<TestFailure<'a>>,
}

/// `test` is one of `program`'s.
pub(crate) fn run<'a>(program: &'a Program, test: &'a Test) -> TestResult<'a> {
    TestResult {
        name: &test.name,
        location: Location::of(&test.code.path, test.position),
        failure: machine::run(program, test).map(TestFailure::new),
    }
}

impl TestResult<'_> {
    pub(crate) fn passed(&self) -> bool {
        self.failure.is_none()
    }

    /// The test's line, and below it why the test failed.
    pub(crate) fn text(&self) -> String {
        let result = if self.passed() { "pass" } else { "fail" };
        let name = escape(self.name);
        let failure = self.failure.as_ref().map_or_default(TestFailure::text);
        format!("{result}  {}  {name}\n{failure}", self.location)
    }
}

/// Why a test failed.
// Keeps the values of the two sides, and not their text, which may be far longer than the source.
#[derive(Serialize)]
#[cfg_attr(test, derive(schemars::JsonSchema))]
struct TestFailure<'a> {
    /// What failed: `expect` for an `expect` that doesn't hold, and `fault` for a fault. A later `fam` may add others, so accept any text.
    #[cfg_attr(test, schemars(with = "String"))]
    kind: FailureKind,
    /// Where the `expect` that doesn't hold stands, or the call that is a fault.
    location: Location,
    /// Why the test failed, in `fam`'s own words.
    reason: String,
    /// The value of the left side of a failed `==`, as code writes it, so a string has its quotes. It is project text and may hold control characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schemars(default, with = "String", extend("sourceText" = true)))]
    actual: Option<Shown<'a>>,
    /// The value of the right side of a failed `==`, as code writes it, so a string has its quotes. It is project text and may hold control characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schemars(default, with = "String", extend("sourceText" = true)))]
    expected: Option<Shown<'a>>,
    /// The value of the left side of a failed `!=`, as code writes it, so a string has its quotes. It is project text and may hold control characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schemars(default, with = "String", extend("sourceText" = true)))]
    left: Option<Shown<'a>>,
    /// The value of the right side of a failed `!=`, as code writes it, so a string has its quotes. It is project text and may hold control characters.
    #[serde(skip_serializing_if = "Option::is_none")]
    #[cfg_attr(test, schemars(default, with = "String", extend("sourceText" = true)))]
    right: Option<Shown<'a>>,
}

#[derive(Serialize)]
#[serde(rename_all = "camelCase")]
enum FailureKind {
    Expect,
    Fault,
}

impl<'a> TestFailure<'a> {
    fn new(failure: Failure<'a>) -> Self {
        let no_sides = |kind, reason: &str| Self {
            kind,
            location: Location::of(failure.path, failure.position),
            reason: reason.to_owned(),
            actual: None,
            expected: None,
            left: None,
            right: None,
        };
        match failure.cause {
            Cause::False => no_sides(FailureKind::Expect, "The condition is `false`."),
            Cause::Compared {
                operator: Operator::Equal,
                left,
                right,
            } => Self {
                actual: Some(Shown(left)),
                expected: Some(Shown(right)),
                ..no_sides(FailureKind::Expect, "The two sides differ.")
            },
            Cause::Compared {
                operator: Operator::NotEqual,
                left,
                right,
            } => Self {
                left: Some(Shown(left)),
                right: Some(Shown(right)),
                ..no_sides(FailureKind::Expect, "The two sides are equal.")
            },
            Cause::Fault(reason) => no_sides(FailureKind::Fault, &reason),
        }
    }

    fn text(&self) -> String {
        let start = match self.kind {
            FailureKind::Expect => "",
            FailureKind::Fault => "Fault: ",
        };
        let sides: String = [
            ("actual", &self.actual),
            ("expected", &self.expected),
            ("left", &self.left),
            ("right", &self.right),
        ]
        .into_iter()
        .filter_map(|(name, side)| {
            let value = escape(&side.as_ref()?.to_string());
            Some(format!("      {name:<8}  {value}\n"))
        })
        .collect();
        format!("      {}  {start}{}\n{sides}", self.location, self.reason)
    }
}

/// A value as code writes it, with its control characters as they are.
struct Shown<'a>(Value<'a>);

impl fmt::Display for Shown<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self.0 {
            Value::Bool(value) => write!(f, "{value}"),
            Value::String(text) => {
                f.write_char('"')?;
                for c in text.chars() {
                    if matches!(c, '"' | '\\') {
                        f.write_char('\\')?;
                    }
                    f.write_char(c)?;
                }
                f.write_char('"')
            }
        }
    }
}

/// The value as `Display` writes it, piece by piece.
impl Serialize for Shown<'_> {
    fn serialize<S: Serializer>(&self, serializer: S) -> Result<S::Ok, S::Error> {
        serializer.collect_str(self)
    }
}

/// The lines below the tests. `chosen_from` is the number of tests in the project, or `None` on a full run.
pub(crate) fn summary(results: &[TestResult], chosen_from: Option<usize>) -> String {
    let passed = results.iter().filter(|result| result.passed()).count();
    let failed = results.iter().filter(|result| !result.passed()).count();
    let ended = format!("{passed} passed, {failed} failed");
    if let Some(all) = chosen_from {
        return format!("\n{} of {}: {ended}\n", results.len(), counted(all, "test"));
    }
    let count = match results.len() {
        0 => "no tests".to_owned(),
        count => format!("\n{}: {ended}", counted(count, "test")),
    };
    format!(
        "{count}\ncaller refusals: 0 of 0 covered, 0 on routes and 0 in caller functions\nchecks of the caller: 0 of 0 make a difference\n"
    )
}
