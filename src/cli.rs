use std::ffi::{OsStr, OsString};
use std::io::{self, Write};
use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::checker::{self, CheckedDeclaration};
use crate::compiler::{self, Unsupported};
use crate::problems::{self, Problem, Report, ToolError, escape, listed};
use crate::runner::{self, TestReport, TestResult};
use crate::syntax::{self, Parse};
use crate::{fmt, project};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Command {
    Check,
    Fmt,
    Test,
}

/// A name, what it stands for and its help line. Help and messages list a table's rows in its order.
type Row<T> = (&'static str, T, &'static str);

const COMMANDS: [Row<Command>; 3] = [
    (CHECK.name, Command::Check, CHECK.about),
    (FMT.name, Command::Fmt, FMT.about),
    (TEST.name, Command::Test, TEST.about),
];

const HELP: &str = "--help";
const SHORT_HELP: &str = "-h";
const HELP_ABOUT: &str = "Prints help";

#[derive(Clone, Copy)]
enum ToolOption {
    Help,
    Version,
}

const TOOL_OPTIONS: [Row<ToolOption>; 2] = [
    (HELP, ToolOption::Help, HELP_ABOUT),
    ("--version", ToolOption::Version, "Prints the version"),
];

#[derive(Clone, Copy)]
enum CommandOption {
    Json,
    Help,
}

const JSON_ROW: Row<CommandOption> = ("--json", CommandOption::Json, "Prints the report as JSON");
const HELP_ROW: Row<CommandOption> = (HELP, CommandOption::Help, HELP_ABOUT);

/// A command's help, the reading of its arguments and the errors for a wrong one come from here.
struct Takes {
    name: &'static str,
    about: &'static str,
    /// Whether it takes a text, the only argument a command can have.
    text: bool,
    options: &'static [Row<CommandOption>],
    /// The list of options follows it in the message.
    option_advice: &'static str,
    argument_advice: &'static str,
}

const CHECK: Takes = Takes {
    name: "check",
    about: "Reports every problem",
    text: false,
    options: &[JSON_ROW, HELP_ROW],
    option_advice: "Run `fam check` alone or with an option",
    argument_advice: "Run `fam check` alone",
};

const FMT: Takes = Takes {
    name: "fmt",
    about: "Writes every file in the one format",
    text: false,
    options: &[HELP_ROW],
    option_advice: "Run `fam check` to see which files `fmt` would change, or `fam fmt` alone or with an option",
    argument_advice: "Run `fam fmt` alone, or `fam check` to see which files it would change",
};

const TEST: Takes = Takes {
    name: "test",
    about: "Runs the project's tests, or those whose name contains a text",
    text: true,
    options: &[JSON_ROW, HELP_ROW],
    option_advice: "Run `fam test` alone, with a part of a test's name, or with an option",
    argument_advice: "Put a text with spaces in quotes, as in `fam test \"a b\"`",
};

#[derive(Default)]
struct Given<'a> {
    json: bool,
    /// `Some` for an empty text too, so that a second text is still an error.
    text: Option<&'a str>,
}

/// `args` are the arguments after the program name. Returns the exit code.
pub(crate) fn run(args: &[OsString], cwd: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match dispatch(args, cwd, out) {
        Ok(code) => code,
        Err(error) => error.print(err),
    }
}

/// The earliest candidate wins a tie.
fn nearest<'a>(word: &str, candidates: &[&'a str]) -> Option<&'a str> {
    const CUTOFF: f64 = 0.7;
    let word = match word.strip_prefix("--") {
        Some(rest) => rest,
        None if is_option(word) => return None,
        None => word,
    };
    let mut best = None;
    let mut best_score = CUTOFF;
    for &candidate in candidates {
        let score = strsim::jaro(word, candidate.strip_prefix("--").unwrap_or(candidate));
        if score > best_score {
            best = Some(candidate);
            best_score = score;
        }
    }
    best
}

/// Matches `word` exactly. Otherwise the error is `unknown`, then the nearest name in `table`, or `advice` and every name when none is near.
fn lookup<T: Copy>(
    word: &str,
    table: &[Row<T>],
    unknown: &str,
    advice: &str,
) -> Result<T, ToolError> {
    if let Some(&(_, value, _)) = table.iter().find(|(name, ..)| *name == word) {
        return Ok(value);
    }
    let names: Vec<&'static str> = table.iter().map(|&(name, ..)| name).collect();
    Err(ToolError::new(match nearest(word, &names) {
        Some(name) => format!("{unknown}. Did you mean `{name}`?"),
        None => format!("{unknown}. {advice}: {}.", listed(&names, "or")),
    }))
}

/// `word` is the option as given, `=` and all. Every option in `table` takes no value.
/// `command` is the command the options belong to, none for `fam`'s own.
/// The one place `-h` is read as `--help`.
fn lookup_option<T: Copy>(
    word: &str,
    table: &[Row<T>],
    command: Option<&str>,
    advice: &str,
) -> Result<T, ToolError> {
    let (name, has_value) = match word.split_once('=') {
        Some((name, _)) => (name, true),
        None => (word, false),
    };
    let named = match command {
        Some(command) => format!("option `{name}` for `{command}`"),
        None => format!("option `{name}`"),
    };
    let key = if name == SHORT_HELP { HELP } else { name };
    let option = lookup(key, table, &format!("unknown {named}"), advice)?;
    if has_value {
        return Err(ToolError::new(format!(
            "{named} takes no value. Pass it with no `=`."
        )));
    }
    Ok(option)
}

fn dispatch(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    let Some((first, rest)) = args.split_first() else {
        return Err(ToolError::new(format!(
            "no command given. Run `fam` with a command: {}.",
            listed(&COMMANDS.map(|(name, ..)| name), "or")
        )));
    };
    let word = read_word(first)?;
    if is_option(word) {
        let option = lookup_option(
            word,
            &TOOL_OPTIONS,
            None,
            "Run `fam` with a command, or with an option",
        )?;
        let text = match option {
            ToolOption::Help => tool_help(),
            ToolOption::Version => format!("fam {}\n", env!("CARGO_PKG_VERSION")),
        };
        print(out, &text)?;
        return Ok(0);
    }
    let command = lookup(
        word,
        &COMMANDS,
        &format!("unknown command `{word}`"),
        "Run `fam` with a command",
    )?;
    match command {
        Command::Check => run_check(rest, cwd, out),
        Command::Fmt => run_fmt(rest, cwd, out),
        Command::Test => run_test(rest, cwd, out),
    }
}

/// `None` when it printed the command's help.
fn read_arguments<'a>(
    takes: &Takes,
    args: &'a [OsString],
    out: &mut dyn Write,
) -> Result<Option<Given<'a>>, ToolError> {
    let mut given = Given::default();
    for arg in args {
        let word = read_word(arg)?;
        if is_option(word) {
            match lookup_option(word, takes.options, Some(takes.name), takes.option_advice)? {
                CommandOption::Json => given.json = true,
                CommandOption::Help => {
                    print(out, &command_help(takes))?;
                    return Ok(None);
                }
            }
        } else if takes.text && given.text.is_none() {
            given.text = Some(word);
        } else {
            return Err(wrong_argument(takes, word));
        }
    }
    Ok(Some(given))
}

fn run_check(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    let Some(Given { json, .. }) = read_arguments(&CHECK, args, out)? else {
        return Ok(0);
    };
    let root = find_project(cwd, CHECK.name)?;
    let report = check(&root)?;
    if json {
        print_json(out, &report)?;
    } else {
        print(out, &report.text())?;
    }
    Ok(report.exit_code())
}

fn run_fmt(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    if read_arguments(&FMT, args, out)?.is_none() {
        return Ok(0);
    }
    let root = find_project(cwd, FMT.name)?;
    let project = project::read(&root)?;
    let mut problems = project.problems;
    let mut wrote = false;
    for source in &project.sources {
        let parse = syntax::parse(source.path(), source.text());
        if let Some(text) = fmt::rewrite(source.text(), &parse) {
            if let Some(problem) = project::write(&root, source, &text)? {
                problems.push(problem);
            } else {
                print(out, &format!("wrote {}\n", escape(source.path())))?;
                wrote = true;
            }
        }
        problems.extend(parse.problems);
    }
    let report = Report::new(problems);
    match (wrote, report.is_empty()) {
        (false, true) => print(out, "nothing to write\n")?,
        (false, false) => print(out, &report.text())?,
        (true, false) => print(out, &format!("\n{}", report.text()))?,
        (true, true) => {}
    }
    Ok(report.exit_code())
}

fn run_test(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    let Some(Given { json, text }) = read_arguments(&TEST, args, out)? else {
        return Ok(0);
    };
    let text = text.unwrap_or_default();
    let root = find_project(cwd, TEST.name)?;
    let (parses, problems, all_read) = parse_project(&root)?;
    let (report, declarations) = check_parses(&parses, problems, all_read);
    if !report.has_only_format_problems() {
        if json {
            print_json(out, &TestReport::new(&report, None))?;
        } else {
            let stopped = report.text() + "no test ran, since a problem above stops them\n";
            print(out, &stopped)?;
        }
        return Ok(report.exit_code());
    }
    let tests: Vec<(usize, &str)> = declarations
        .iter()
        .enumerate()
        .filter_map(|(index, declaration)| Some((index, declaration.test_name.as_deref()?)))
        .collect();
    let chosen: Vec<usize> = tests
        .iter()
        .filter(|(_, name)| name.contains(text))
        .map(|&(index, _)| index)
        .collect();
    let program = compiler::compile(&declarations, &chosen).map_err(cant_run)?;
    if !json && !report.is_empty() {
        print(out, &format!("{}\n", report.text()))?;
    }
    let mut results = Vec::new();
    for test in &program.tests {
        let result = runner::run(&program, test);
        if !json {
            print(out, &result.text())?;
        }
        results.push(result);
    }
    if json {
        print_json(out, &TestReport::new(&report, Some(&results)))?;
    } else if results.is_empty() && !text.is_empty() {
        let no_match = format!(
            "no test matched `{}`. `fam test` chooses tests by name, never by file.\n",
            escape(text)
        );
        print(out, &no_match)?;
    } else {
        let chosen_from = (!text.is_empty()).then_some(tests.len());
        print(out, &runner::summary(&results, chosen_from))?;
    }
    let passed = report.is_empty() && !results.is_empty() && results.iter().all(TestResult::passed);
    Ok(u8::from(!passed))
}

fn cant_run(unsupported: Unsupported) -> ToolError {
    let Unsupported { form, at, root } = unsupported;
    ToolError::new(format!(
        "can't run {form} yet, at {at}, which the test at {root} reaches, so no test ran. `fam test <text>` runs only the tests whose name contains the text."
    ))
}

/// Any word that starts with `-`, `-` alone included.
fn is_option(word: &str) -> bool {
    word.starts_with('-')
}

fn wrong_argument(takes: &Takes, word: &str) -> ToolError {
    let (name, advice) = (takes.name, takes.argument_advice);
    ToolError::new(if takes.text {
        format!("`{name}` takes one text, but got `{word}` too. {advice}.")
    } else {
        format!("`{name}` takes no arguments, but got `{word}`. {advice}.")
    })
}

fn tool_help() -> String {
    format!(
        "Usage: fam <command> [options]\n\n{}\n\n{}\n\nRun `fam <command> --help` for a command's options.\n",
        help_block("Commands", &COMMANDS),
        help_block("Options", &TOOL_OPTIONS),
    )
}

fn command_help(takes: &Takes) -> String {
    let (name, about) = (takes.name, takes.about);
    let argument = if takes.text { " [text]" } else { "" };
    format!(
        "{about}\n\nUsage: fam {name}{argument} [options]\n\n{}\n",
        help_block("Options", takes.options)
    )
}

/// `--help` shows with its `-h`.
fn help_block<T>(title: &str, rows: &[Row<T>]) -> String {
    let shown = |name: &str| {
        if name == HELP {
            format!("{SHORT_HELP}, {HELP}")
        } else {
            name.to_owned()
        }
    };
    let width = rows
        .iter()
        .map(|&(name, ..)| shown(name).len())
        .max()
        .unwrap_or(0);
    let mut lines = vec![format!("{title}:")];
    lines.extend(
        rows.iter()
            .map(|&(name, _, about)| format!("  {:<width$}  {about}", shown(name))),
    );
    lines.join("\n")
}

/// The nearest at or above `cwd`. `command` is the command the message says to run inside one.
fn find_project(cwd: &Path, command: &str) -> Result<PathBuf, ToolError> {
    project::find(cwd)?.ok_or_else(|| {
        ToolError::new(format!(
            "no `fam.project` in this folder or any above it. A project is the folder that holds `fam.project`. Run `fam {command}` inside one."
        ))
    })
}

/// Flushes `stdout`.
fn print(stdout: &mut dyn Write, text: &str) -> Result<(), ToolError> {
    stdout
        .write_all(text.as_bytes())
        .and_then(|()| stdout.flush())
        .map_err(cant_write)
}

/// Flushes `stdout`.
fn print_json(stdout: &mut dyn Write, report: &impl Serialize) -> Result<(), ToolError> {
    problems::write_json(stdout, report).map_err(cant_write)
}

fn cant_write(_: io::Error) -> ToolError {
    ToolError::new("can't write to stdout. Check that it is open, then run `fam` again.")
}

pub(crate) fn check(root: &Path) -> Result<Report, ToolError> {
    let (parses, problems, all_read) = parse_project(root)?;
    let (report, _) = check_parses(&parses, problems, all_read);
    Ok(report)
}

/// The parse of each source, the problems that need no other source, and whether every source was read.
fn parse_project(root: &Path) -> Result<(Vec<Parse>, Vec<Problem>, bool), ToolError> {
    let project = project::read(root)?;
    let mut problems = project.problems;
    let mut parses = Vec::new();
    for source in project.sources {
        parses.push(parse(source.path(), source.text(), &mut problems));
    }
    Ok((parses, problems, project.all_read))
}

/// The rest of a check, on the three that `parse_project` gives.
fn check_parses(
    parses: &[Parse],
    mut problems: Vec<Problem>,
    all_read: bool,
) -> (Report, Vec<CheckedDeclaration<'_>>) {
    let checked = checker::check(parses, all_read);
    problems.extend(checked.problems);
    (Report::new(problems), checked.declarations)
}

/// Runs the steps of a check that need one source alone. `problems` gains what they find, and the parse keeps none of it.
pub(crate) fn parse(path: &str, text: &str, problems: &mut Vec<Problem>) -> Parse {
    let mut parse = syntax::parse(path, text);
    problems.extend(fmt::check(text, &parse));
    problems.append(&mut parse.problems);
    parse
}

fn read_word(arg: &OsStr) -> Result<&str, ToolError> {
    arg.to_str().ok_or_else(|| {
        ToolError::new("an argument isn't valid Unicode. Pass each argument as Unicode text.")
    })
}
