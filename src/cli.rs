use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::{Path, PathBuf};

use crate::problems::{Report, ToolError, escape};
use crate::{fmt, project, syntax};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Command {
    Check,
    Fmt,
}

/// Messages name the commands in this order.
const COMMANDS: [(&str, Command); 2] = [("check", Command::Check), ("fmt", Command::Fmt)];

#[derive(Clone, Copy)]
enum CheckOption {
    Json,
}

const CHECK_OPTIONS: [(&str, CheckOption); 1] = [("--json", CheckOption::Json)];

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
    table: &[(&'static str, T)],
    unknown: &str,
    advice: &str,
) -> Result<T, ToolError> {
    if let Some(&(_, value)) = table.iter().find(|(name, _)| *name == word) {
        return Ok(value);
    }
    let names: Vec<&'static str> = table.iter().map(|&(name, _)| name).collect();
    Err(ToolError::new(match nearest(word, &names) {
        Some(name) => format!("{unknown}. Did you mean `{name}`?"),
        None => format!("{unknown}. {advice}: {}.", name_list(table)),
    }))
}

fn dispatch(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    let Some((first, rest)) = args.split_first() else {
        return Err(ToolError::new(format!(
            "no command given. Run `fam` with a command: {}.",
            name_list(&COMMANDS)
        )));
    };
    let word = unicode(first)?;
    if is_option(word) {
        return Err(ToolError::new(format!(
            "`fam` takes no options, but got `{word}`. Run `fam` with a command: {}.",
            name_list(&COMMANDS)
        )));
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
        let word = unicode(arg)?;
        if !is_option(word) {
            return Err(takes_no("check", word, ""));
        }
        let option = lookup(
            word,
            &CHECK_OPTIONS,
            &format!("unknown option `{word}` for `check`"),
            "Run `fam check` alone or with an option",
        )?;
        match option {
            CheckOption::Json => json = true,
        }
    }
    let root = find_project(cwd, "check")?;
    let report = check(&root)?;
    print(out, &if json { report.json() } else { report.text() })?;
    Ok(report.exit_code())
}

fn run_fmt(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    if let Some(arg) = args.first() {
        return Err(takes_no(
            "fmt",
            unicode(arg)?,
            ", or `fam check` to see which files it would change",
        ));
    }
    let root = find_project(cwd, "fmt")?;
    let project::Project {
        mut sources,
        mut problems,
    } = project::read(&root)?;
    // As text, not as paths, so the files are written in the order their problems print.
    sources.sort_by(|a, b| a.path().cmp(b.path()));
    let mut wrote = false;
    for source in &sources {
        let parse = syntax::parse(source.path(), source.text());
        if let Some(text) = fmt::rewrite(source.text(), &parse) {
            project::write(&root, source, &text)?;
            print(out, &format!("wrote {}\n", escape(source.path())))?;
            wrote = true;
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

/// `word` is an option or an argument, and `command` takes none of that kind. `more` goes after "Run `fam <command>` alone".
fn takes_no(command: &str, word: &str, more: &str) -> ToolError {
    let what = if is_option(word) {
        "options"
    } else {
        "arguments"
    };
    ToolError::new(format!(
        "`{command}` takes no {what}, but got `{word}`. Run `fam {command}` alone{more}."
    ))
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
    for source in &project.sources {
        let parse = syntax::parse(source.path(), source.text());
        problems.extend(fmt::check(source.path(), source.text(), &parse));
        problems.extend(parse.problems);
    }
    Ok(Report::new(problems))
}

fn unicode(arg: &OsStr) -> Result<&str, ToolError> {
    arg.to_str().ok_or_else(|| {
        ToolError::new("an argument isn't valid Unicode. Pass each argument as Unicode text.")
    })
}

fn name_list<T>(table: &[(&str, T)]) -> String {
    table
        .iter()
        .map(|(name, _)| format!("`{name}`"))
        .collect::<Vec<_>>()
        .join(", ")
}
