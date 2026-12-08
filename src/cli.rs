use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::Path;

use crate::problems::{Report, ToolError};
use crate::{project, syntax};

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Command {
    Check,
}

/// Every command, in the order messages name them.
const COMMANDS: [(&str, Command); 1] = [("check", Command::Check)];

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
    if word.starts_with('-') {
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
    }
}

fn run_check(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<u8, ToolError> {
    let mut json = false;
    for arg in args {
        let word = unicode(arg)?;
        if !word.starts_with('-') {
            return Err(ToolError::new(format!(
                "`check` takes no arguments, but got `{word}`. Run `fam check` alone."
            )));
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
    let Some(root) = project::find(cwd)? else {
        return Err(ToolError::new(
            "no `fam.project` in this folder or any above it. A project is the folder that holds `fam.project`. Run `fam check` inside one.",
        ));
    };
    let report = check(&root)?;
    let output = if json { report.json() } else { report.text() };
    out.write_all(output.as_bytes())
        .and_then(|()| out.flush())
        .map_err(|_| {
            ToolError::new("can't write to stdout. Check that it is open, then run `fam` again.")
        })?;
    Ok(report.exit_code())
}

/// Checks the project whose folder is `root`.
pub(crate) fn check(root: &Path) -> Result<Report, ToolError> {
    let project = project::read(root)?;
    let mut problems = project.problems;
    for source in &project.sources {
        problems.extend(syntax::parse(&source.path, &source.text).problems);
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
