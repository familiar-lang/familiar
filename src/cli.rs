use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::problems::{Report, ToolError, escape};
use crate::{checker, fmt, project, syntax};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Command {
    Check,
    Fmt,
}

/// A name, what it stands for and its help line. Help and messages list a table's rows in its order.
type Row<T> = (&'static str, T, &'static str);

const CHECK_ABOUT: &str = "Reports every problem";
const FMT_ABOUT: &str = "Writes every file in the one format";

const COMMANDS: [Row<Command>; 2] = [
    ("check", Command::Check, CHECK_ABOUT),
    ("fmt", Command::Fmt, FMT_ABOUT),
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
enum CheckOption {
    Json,
    Help,
}

const CHECK_OPTIONS: [Row<CheckOption>; 2] = [
    ("--json", CheckOption::Json, "Prints the report as JSON"),
    (HELP, CheckOption::Help, HELP_ABOUT),
];

#[derive(Clone, Copy)]
enum FmtOption {
    Help,
}

const FMT_OPTIONS: [Row<FmtOption>; 1] = [(HELP, FmtOption::Help, HELP_ABOUT)];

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
        None => format!("{unknown}. {advice}: {}.", name_list(table)),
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
            name_list(&COMMANDS)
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
    }
}

fn run_check(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    let mut json = false;
    for arg in args {
        let word = read_word(arg)?;
        if !is_option(word) {
            return Err(takes_no_arguments("check", word, ""));
        }
        let option = lookup_option(
            word,
            &CHECK_OPTIONS,
            Some("check"),
            "Run `fam check` alone or with an option",
        )?;
        match option {
            CheckOption::Json => json = true,
            CheckOption::Help => {
                print(out, &command_help("check", CHECK_ABOUT, &CHECK_OPTIONS))?;
                return Ok(0);
            }
        }
    }
    let root = find_project(cwd, "check")?;
    let report = check(&root)?;
    print(out, &if json { report.json() } else { report.text() })?;
    Ok(report.exit_code())
}

fn run_fmt(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    if let Some(arg) = args.first() {
        let word = read_word(arg)?;
        if !is_option(word) {
            return Err(takes_no_arguments(
                "fmt",
                word,
                ", or `fam check` to see which files it would change",
            ));
        }
        let FmtOption::Help = lookup_option(
            word,
            &FMT_OPTIONS,
            Some("fmt"),
            "Run `fam check` to see which files `fmt` would change, or `fam fmt` alone or with an option",
        )?;
        print(out, &command_help("fmt", FMT_ABOUT, &FMT_OPTIONS))?;
        return Ok(0);
    }
    let root = find_project(cwd, "fmt")?;
    let project::Project {
        mut sources,
        mut problems,
        all_read: _,
    } = project::read(&root)?;
    // As text, not as paths, so the files are written in the order their problems print.
    sources.sort_by(|a, b| a.path().cmp(b.path()));
    let mut wrote = false;
    for source in &sources {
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

/// Any word that starts with `-`, `-` alone included.
fn is_option(word: &str) -> bool {
    word.starts_with('-')
}

/// `more` goes after "Run `fam <command>` alone".
fn takes_no_arguments(command: &str, word: &str, more: &str) -> ToolError {
    ToolError::new(format!(
        "`{command}` takes no arguments, but got `{word}`. Run `fam {command}` alone{more}."
    ))
}

fn tool_help() -> String {
    format!(
        "Usage: fam <command> [options]\n\n{}\n\n{}\n\nRun `fam <command> --help` for a command's options.\n",
        help_block("Commands", &COMMANDS),
        help_block("Options", &TOOL_OPTIONS),
    )
}

fn command_help<T>(command: &str, about: &str, options: &[Row<T>]) -> String {
    format!(
        "{about}\n\nUsage: fam {command} [options]\n\n{}\n",
        help_block("Options", options)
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
        .map_err(|_| {
            ToolError::new("can't write to stdout. Check that it is open, then run `fam` again.")
        })
}

/// `fuzz::source` runs the same steps on one source, so a step added here goes there too.
pub(crate) fn check(root: &Path) -> Result<Report, ToolError> {
    let project = project::read(root)?;
    let mut problems = project.problems;
    let mut parses = Vec::new();
    for source in project.sources {
        let parse = syntax::parse(source.path(), source.text());
        problems.extend(fmt::check(source.text(), &parse));
        parses.push(parse);
    }
    problems.extend(checker::check(&parses, project.all_read));
    problems.extend(parses.into_iter().flat_map(|parse| parse.problems));
    Ok(Report::new(problems))
}

fn read_word(arg: &OsStr) -> Result<&str, ToolError> {
    arg.to_str().ok_or_else(|| {
        ToolError::new("an argument isn't valid Unicode. Pass each argument as Unicode text.")
    })
}

fn name_list<T>(table: &[Row<T>]) -> String {
    table
        .iter()
        .map(|(name, ..)| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
