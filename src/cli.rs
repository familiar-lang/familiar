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

/// Every command, in the order messages name them.
const COMMANDS: [(&str, Command); 2] = [("check", Command::Check), ("fmt", Command::Fmt)];

#[derive(Clone, Copy)]
enum CheckOption {
    Json,
}

/// Every option of `check`.
const CHECK_OPTIONS: [(&str, CheckOption); 1] = [("--json", CheckOption::Json)];

/// Runs the command in `args`, the arguments after the program name, from the folder `cwd`, and returns the exit code.
pub(crate) fn run(args: &[OsString], cwd: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match dispatch(args, cwd, out) {
        Ok(code) => code,
        Err(error) => error.print(err),
    }
}

/// The candidate nearest to `word` by optimal string alignment distance, the earliest among equals.
#[expect(
    clippy::expect_used,
    reason = "callers pass a table of commands or options, which is never empty"
)]
fn nearest<'a>(word: &str, candidates: &[&'a str]) -> &'a str {
    candidates
        .iter()
        .copied()
        .min_by_key(|candidate| strsim::osa_distance(word, candidate))
        .expect("callers pass at least one candidate")
}

/// The value `word` names in `table`, matched exactly, or else the nearest name in it.
fn lookup<T: Copy>(word: &str, table: &[(&'static str, T)]) -> Result<T, &'static str> {
    table
        .iter()
        .find(|(name, _)| *name == word)
        .map(|&(_, value)| value)
        .ok_or_else(|| {
            let names: Vec<&'static str> = table.iter().map(|&(name, _)| name).collect();
            nearest(word, &names)
        })
}

fn dispatch(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    let Some((first, rest)) = args.split_first() else {
        return Err(ToolError::new(format!(
            "no command given. Run `fam` with a command: {}.",
            command_list()
        )));
    };
    let word = unicode(first)?;
    if is_option(word) {
        return Err(ToolError::new(format!(
            "`fam` takes no options, but got `{word}`. Run `fam` with a command: {}.",
            command_list()
        )));
    }
    let command = lookup(word, &COMMANDS).map_err(|nearest| {
        ToolError::new(format!(
            "unknown command `{word}`. Did you mean `{nearest}`?"
        ))
    })?;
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
        let option = lookup(word, &CHECK_OPTIONS).map_err(|nearest| {
            ToolError::new(format!(
                "unknown option `{word}` for `check`. Did you mean `{nearest}`?"
            ))
        })?;
        match option {
            CheckOption::Json => json = true,
        }
    }
    let root = find(cwd, "check")?;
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
    let root = find(cwd, "fmt")?;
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

/// Whether `word` is an option: a word that starts with `-`, `-` alone included.
fn is_option(word: &str) -> bool {
    word.starts_with('-')
}

/// The tool error for `word`, an option or an argument given to `command`, which takes none of that kind. `more` goes after "Run `fam <command>` alone".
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

/// The project folder at or above `cwd`. `command` is the command the message says to run inside one.
fn find(cwd: &Path, command: &str) -> Result<PathBuf, ToolError> {
    project::find(cwd)?.ok_or_else(|| {
        ToolError::new(format!(
            "no `fam.project` in this folder or any above it. A project is the folder that holds `fam.project`. Run `fam {command}` inside one."
        ))
    })
}

/// Writes `text` to stdout, `out`, and flushes it.
fn print(out: &mut dyn Write, text: &str) -> Result<(), ToolError> {
    out.write_all(text.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|_| {
            ToolError::new("can't write to stdout. Check that it is open, then run `fam` again.")
        })
}

/// Checks the project whose folder is `root`. `fuzz::source` runs the same steps on one source, so a step added here goes there too.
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

fn command_list() -> String {
    COMMANDS.map(|(name, _)| format!("`{name}`")).join(", ")
}
