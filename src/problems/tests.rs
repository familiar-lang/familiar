use serde_json::{Value, json};
use strum::IntoEnumIterator;

use super::{Code, LineStarts, Location, Position, Problem, Report, block, escape, listed};

mod examples;

const SCHEMA_FILE: &str = include_str!("../../schemas/check.schema.json");

impl Problem {
    pub(crate) fn location(&self) -> &Location {
        &self.location
    }

    pub(crate) fn path(&self) -> &str {
        &self.location.path
    }

    pub(crate) fn position(&self) -> Option<Position> {
        self.location.position
    }

    pub(crate) fn reason(&self) -> &str {
        &self.reason
    }

    pub(crate) fn see(&self) -> Option<&Location> {
        self.see.as_ref()
    }

    pub(crate) fn formatted(&self) -> Option<&str> {
        self.formatted.as_deref()
    }
}

impl Position {
    pub(crate) fn new(line: usize, column: usize) -> Self {
        Self { line, column }
    }
}

#[test]
fn escape_writes_control_characters_but_tab_as_unicode_escapes() {
    assert_eq!(
        escape("a\u{1b}\t\n\r\u{7f}\u{9b}é"),
        "a\\u{1b}\t\\u{a}\\u{d}\\u{7f}\\u{9b}é"
    );
}

#[test]
fn listed_words_have_commas_between_and_a_word_before_the_last() {
    for (words, list) in [
        (&["a"][..], "`a`"),
        (&["a", "b"], "`a` or `b`"),
        (&["a", "b", "c"], "`a`, `b` or `c`"),
    ] {
        assert_eq!(listed(words, "or"), list);
    }
}

#[test]
fn codes_print_as_fam_and_four_digits() {
    assert_eq!(Code::NotUtf8.to_string(), "FAM0001");
    assert_eq!(Code::UnhandledFailure.to_string(), "FAM0031");
}

#[test]
fn every_code_has_a_distinct_lowercase_title() {
    let titles: Vec<_> = Code::iter().map(Code::title).collect();
    for (i, title) in titles.iter().enumerate() {
        let mut words = title.strip_suffix(" UTF-8").unwrap_or(title).split(' ');
        assert!(
            words.all(|word| !word.is_empty() && word.bytes().all(|b| b.is_ascii_lowercase())),
            "{title:?} has a word that isn't lowercase letters alone"
        );
        assert!(!titles[..i].contains(title), "{title:?} is used twice");
    }
}

#[test]
fn positions_count_lines_and_utf8_columns_from_1() {
    let lines = LineStarts::new(b"ab\nc\xc3\xa9x");
    assert_eq!(lines.position(0), Position { line: 1, column: 1 });
    assert_eq!(lines.position(3), Position { line: 2, column: 1 });
    assert_eq!(lines.position(6), Position { line: 2, column: 4 });
    assert_eq!(lines.position(7), Position { line: 2, column: 5 });

    let marked = LineStarts::new("\u{feff}ab\nc".as_bytes());
    assert_eq!(marked.position(3), Position { line: 1, column: 1 });
    assert_eq!(marked.position(4), Position { line: 1, column: 2 });
    assert_eq!(marked.position(0), Position { line: 1, column: 1 });
    assert_eq!(marked.position(6), Position { line: 2, column: 1 });
}

#[test]
fn a_location_escapes_control_characters_in_its_path() {
    assert_eq!(
        Location::file("a\u{1b}b\n\r\u{7f}\u{9b}é").to_string(),
        r"a\u{1b}b\u{a}\u{d}\u{7f}\u{9b}é"
    );
}

/// At line 1 column 1 when `positioned`, or about the whole file.
fn problem(code: Code, path: &str, positioned: bool) -> Problem {
    let location = if positioned {
        Location::line(path, 1)
    } else {
        Location::file(path)
    };
    Problem::new(code, location, "the reason")
}

#[test]
fn text_puts_the_location_at_column_48() {
    let report = Report::new(vec![problem(Code::LanguageLine, "fam.project", true)]);
    assert_eq!(
        report.text(),
        format!(
            "FAM0002  language line{}fam.project:1\n         the reason\n\n1 problem\n",
            " ".repeat(25)
        )
    );
}

#[test]
fn a_whole_file_problem_prints_its_path_alone() {
    let report = Report::new(vec![problem(Code::LanguageLine, "fam.project", false)]);
    let text = report.text();
    let head = text.lines().next().unwrap_or_default();
    assert!(head.ends_with("  fam.project"), "{text:?}");
}

#[test]
fn a_long_title_pushes_the_location_two_spaces_past_it() {
    let title = "t".repeat(40);
    let text = block("FAM0002", &title, &Location::file("fam.project"), "r");
    assert_eq!(
        text,
        format!("FAM0002  {title}  fam.project\n         r\n\n")
    );
}

#[test]
fn a_formatted_line_prints_escaped_under_the_reason() {
    let problem = Problem::format(Location::line("a.fam", 2), "\u{1b}a\u{7f}\tb");
    assert_eq!(
        Report::new(vec![problem]).text(),
        format!(
            "FAM0006  format problem{}a.fam:2\n         Run `fam fmt`, which writes every file in the one format.\n\nfmt      \\u{{1b}}a\\u{{7f}}\tb\n\n1 problem\n",
            " ".repeat(24)
        )
    );
}

#[test]
fn an_empty_formatted_line_prints_nothing() {
    let empty = Problem::format(Location::line("a.fam", 2), "");
    let plain = Problem::new(
        Code::Format,
        Location::line("a.fam", 2),
        empty.reason().to_owned(),
    );
    assert_eq!(
        Report::new(vec![empty]).text(),
        Report::new(vec![plain]).text()
    );
}

#[test]
fn a_name_fills_the_reason_in_text_and_stays_apart_in_json() {
    let reason = "`{0}` is {taken}, so nothing else is `{0}`.";
    let problem = Problem::new(Code::NameClash, Location::line("b\u{9b}.fam", 2), reason)
        .naming("f\u{1b}")
        .seeing(Location::line("a\u{7f}.fam", 3));
    let report = Report::new(vec![problem]);
    assert_eq!(
        report.text(),
        format!(
            "FAM0008  name clash{}b\\u{{9b}}.fam:2\n         `f\\u{{1b}}` is {{taken}}, so nothing else is `f\\u{{1b}}`.\n\nsee      a\\u{{7f}}.fam:3\n\n1 problem\n",
            " ".repeat(28)
        )
    );
    let json: Value = serde_json::from_str(&report.json()).unwrap();
    let problem = &json["problems"][0];
    assert_eq!(problem["reason"], reason);
    assert_eq!(problem["names"], json!(["f\u{1b}"]));
    assert_eq!(
        problem["see"],
        json!({"path": "a\u{7f}.fam", "line": 3, "column": 1})
    );
}

#[test]
fn a_name_of_more_than_160_characters_is_cut_in_text_and_in_json() {
    // Each of these letters is one character, four bytes and two UTF-16 units.
    let start = "\u{20000}".repeat(156);
    for (end, shown) in [("abc", "abc"), ("wxyz", "...")] {
        let problem = Problem::new(Code::NameClash, Location::line("a.fam", 1), "It is `{0}`.")
            .naming(&format!("\u{9b}{start}{end}"));
        let report = Report::new(vec![problem]);
        let text = report.text();
        let quoted = format!("`\\u{{9b}}{start}{shown}`");
        assert!(text.contains(&quoted), "{text}");
        let json: Value = serde_json::from_str(&report.json()).unwrap();
        assert_eq!(
            json["problems"][0]["names"],
            json!([format!("\u{9b}{start}{shown}")])
        );
    }
}

#[test]
fn a_brace_is_a_brace_in_a_problem_with_no_names() {
    let reason = r#"Python's `"{0}".format(x)` isn't a form here."#;
    let problem = Problem::new(Code::Syntax, Location::line("a.fam", 1), reason);
    let report = Report::new(vec![problem]);
    assert!(report.text().contains(reason), "{}", report.text());
    let json: Value = serde_json::from_str(&report.json()).unwrap();
    assert_eq!(json["problems"][0]["reason"], reason);
}

#[test]
fn summary_counts_problems() {
    assert_eq!(Report::new(Vec::new()).text(), "no problems\n");
    let two = Report::new(vec![
        problem(Code::LanguageLine, "b.fam", true),
        problem(Code::LanguageLine, "a/x.fam", true),
    ]);
    assert_eq!(
        two.text(),
        "\
FAM0002  language line                         a/x.fam:1
         the reason

FAM0002  language line                         b.fam:1
         the reason

2 problems
"
    );
}

#[test]
fn json_escapes_esc_del_and_c1_in_a_path() {
    let report = Report::new(vec![problem(
        Code::NotUtf8,
        "a\u{1b}\u{7f}\u{9b}é.fam",
        true,
    )]);
    let json = report.json();
    assert!(
        json.contains(r#""path":"a\u001b\u007f\u009bé.fam""#),
        "{json}"
    );
    assert!(!json.contains(['\u{1b}', '\u{7f}', '\u{9b}']), "{json}");
}

#[test]
fn json_escapes_all_of_del_and_c1_and_nothing_past_them() {
    let path = "\t\u{1b}~\u{7f}\u{80}\u{9f}\u{a0}é";
    let json = Report::new(vec![problem(Code::NotUtf8, path, true)]).json();
    let expected = format!(r#""path":"\t\u001b~\u007f\u0080\u009f{}é""#, '\u{a0}');
    assert!(json.contains(&expected), "{json}");
    assert!(
        !json.contains(['\t', '\u{1b}', '\u{7f}', '\u{80}', '\u{9f}']),
        "{json}"
    );
}

#[test]
fn json_escapes_control_characters_in_a_formatted_line() {
    let problem = Problem::format(Location::line("a.fam", 1), "\u{1b}a\u{7f}");
    let json = Report::new(vec![problem]).json();
    assert!(json.contains(r#""formatted":"\u001ba\u007f""#), "{json}");
    assert!(!json.contains(['\u{1b}', '\u{7f}']), "{json}");
}

#[test]
fn an_empty_formatted_line_is_an_empty_string_in_json() {
    let json = Report::new(vec![Problem::format(Location::line("a.fam", 1), "")]).json();
    assert!(json.contains(r#""formatted":"""#), "{json}");
}

/// Pretty-printed with a final LF.
fn generated_schema() -> String {
    let schema = schemars::schema_for!(Report);
    format!("{}\n", serde_json::to_string_pretty(&schema).unwrap())
}

fn schema_file_validator() -> jsonschema::Validator {
    let schema: Value = serde_json::from_str(SCHEMA_FILE).unwrap();
    jsonschema::validator_for(&schema).unwrap()
}

#[test]
fn the_schema_file_matches_the_report() {
    let generated = generated_schema();
    assert!(
        SCHEMA_FILE == generated,
        "schemas/check.schema.json differs from the schema the report types give. Copy this into it:\n{generated}"
    );
}

#[test]
fn the_schema_fixes_the_version_the_unit_and_the_code_shape() {
    let schema: Value = serde_json::from_str(&generated_schema()).unwrap();
    let properties = &schema["properties"];
    assert_eq!(properties["formatVersion"]["const"], 1);
    assert_eq!(properties["positionEncoding"]["const"], "utf-8");
    let problem = &schema["$defs"]["Problem"]["properties"];
    assert_eq!(problem["code"]["pattern"], "^FAM[0-9]{4}$");
    let location = &schema["$defs"]["Location"];
    assert_eq!(location["properties"]["line"]["minimum"], 1);
    assert_eq!(location["properties"]["column"]["minimum"], 1);
    assert_eq!(
        location["dependentRequired"],
        json!({"line": ["column"], "column": ["line"]})
    );
    assert_eq!(location["properties"]["path"]["sourceText"], true);
    assert_eq!(problem["formatted"]["sourceText"], true);
    assert_eq!(problem["names"]["sourceText"], true);
    assert_eq!(problem["names"]["minItems"], 1);
    let text = schema.to_string();
    assert!(!text.contains("severity"), "{text}");
    assert!(!text.contains("additionalProperties"), "{text}");
}

#[test]
fn json_output_matches_the_schema() {
    let validator = schema_file_validator();
    let parse = |json: &str| -> Value { serde_json::from_str(json).unwrap() };
    let clean = Report::new(Vec::new()).json();
    let positioned = Report::new(vec![problem(Code::NotUtf8, "a.fam", true)]).json();
    let whole_file = Report::new(vec![problem(Code::Link, "a.fam", false)]).json();
    let format = Report::new(vec![Problem::format(Location::line("a.fam", 1), "a")]).json();
    let clash = problem(Code::NameClash, "b.fam", true)
        .naming("f")
        .seeing(Location::line("a.fam", 1));
    let clash = Report::new(vec![clash]).json();
    for json in [&clean, &positioned, &whole_file, &format, &clash] {
        let instance = parse(json);
        let result = validator.validate(&instance);
        assert!(result.is_ok(), "{json}: {result:?}");
    }

    let mut with_fixes = parse(&positioned);
    with_fixes["problems"][0]["fixes"] = json!([]);
    assert!(validator.is_valid(&with_fixes), "{with_fixes}");

    for (json, field) in [(&format, "formatted"), (&clash, "names"), (&clash, "see")] {
        let mut null = parse(json);
        null["problems"][0][field] = Value::Null;
        assert!(!validator.is_valid(&null), "{null}");
    }

    let version_2 = clean.replace(r#""formatVersion":1"#, r#""formatVersion":2"#);
    assert!(!validator.is_valid(&parse(&version_2)), "{version_2}");
}

#[test]
fn the_schema_rejects_half_a_position_and_accepts_every_code() {
    let validator = schema_file_validator();
    let positioned = Report::new(vec![problem(Code::NotUtf8, "a.fam", true)]).json();
    for key in ["line", "column"] {
        let mut half: Value = serde_json::from_str(&positioned).unwrap();
        let location = half["problems"][0]["location"].as_object_mut().unwrap();
        assert!(location.remove(key).is_some(), "{positioned}");
        assert!(!validator.is_valid(&half), "{half}");
    }

    let every_code = Report::new(
        Code::iter()
            .map(|code| problem(code, "a.fam", true))
            .collect(),
    )
    .json();
    let instance: Value = serde_json::from_str(&every_code).unwrap();
    let result = validator.validate(&instance);
    assert!(result.is_ok(), "{every_code}: {result:?}");
}

#[test]
fn problems_sort_by_path_then_position_then_code() {
    let at = |line, column| Some(Position { line, column });
    let problems = [
        ("b", at(1, 1), Code::LanguageLine),
        ("a", at(2, 1), Code::LanguageLine),
        ("a", at(1, 2), Code::LanguageLine),
        ("a", at(1, 1), Code::LanguageLine),
        ("a", at(1, 1), Code::NotUtf8),
        ("a", None, Code::LanguageLine),
        ("B", at(9, 9), Code::LanguageLine),
    ];
    let report = Report::new(
        problems
            .iter()
            .map(|&(path, position, code)| {
                let location = Location {
                    path: path.to_owned(),
                    position,
                };
                Problem::new(code, location, "")
            })
            .collect(),
    );
    let order: Vec<_> = report
        .problems
        .iter()
        .map(|problem| {
            let location = &problem.location;
            (location.path.as_str(), location.position, problem.code)
        })
        .collect();
    assert_eq!(
        order,
        [
            ("B", at(9, 9), Code::LanguageLine),
            ("a", None, Code::LanguageLine),
            ("a", at(1, 1), Code::NotUtf8),
            ("a", at(1, 1), Code::LanguageLine),
            ("a", at(1, 2), Code::LanguageLine),
            ("a", at(2, 1), Code::LanguageLine),
            ("b", at(1, 1), Code::LanguageLine),
        ]
    );
}
