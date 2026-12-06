use std::ffi::{OsStr, OsString};
use std::io::Write;
use std::path::Path;

use crate::problems::ToolError;
use crate::project;

#[cfg(test)]
mod tests;

#[derive(Clone, Copy)]
enum Command {
    Check,
}

/// Every command, in the order messages name them.
const COMMANDS: [(&str, Command); 1] = [("check", Command::Check)];

/// Runs the command in `args`, the arguments after the program name, from the folder `cwd`, and returns the exit code.
pub(crate) fn run(args: &[OsString], cwd: &Path, out: &mut dyn Write, err: &mut dyn Write) -> u8 {
    match dispatch(args, cwd, out) {
        Ok(()) => 0,
        Err(error) => error.print(err),
    }
}

/// The candidate nearest to `word` by optimal string alignment distance, the earliest among equals.
#[expect(
    clippy::expect_used,
    reason = "callers pass the command table, which is never empty"
)]
fn nearest<'a>(word: &str, candidates: &[&'a str]) -> &'a str {
    candidates
        .iter()
        .copied()
        .min_by_key(|candidate| strsim::osa_distance(word, candidate))
        .expect("callers pass at least one candidate")
}

fn dispatch(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<(), ToolError> {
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
    let Some(&(_, command)) = COMMANDS.iter().find(|(name, _)| *name == word) else {
        let nearest = nearest(word, &COMMANDS.map(|(name, _)| name));
        return Err(ToolError::new(format!(
            "unknown command `{word}`. Did you mean `{nearest}`?"
        )));
    };
    match command {
        Command::Check => check(rest, cwd, out),
    }
}

fn check(args: &[OsString], cwd: &Path, out: &mut dyn Write) -> Result<(), ToolError> {
    if let Some(arg) = args.first() {
        let word = unicode(arg)?;
        let what = if word.starts_with('-') {
            "options"
        } else {
            "arguments"
        };
        return Err(ToolError::new(format!(
            "`check` takes no {what}, but got `{word}`. Run `fam check` alone."
        )));
    }
    if project::find(cwd)?.is_none() {
        return Err(ToolError::new(
            "no `fam.project` in this folder or any above it. A project is the folder that holds `fam.project`. Run `fam check` inside one.",
        ));
    }
    out.write_all(b"no problems\n")
        .and_then(|()| out.flush())
        .map_err(|_| {
            ToolError::new("can't write to stdout. Check that it is open, then run `fam` again.")
        })
}

fn unicode(arg: &OsStr) -> Result<&str, ToolError> {
    arg.to_str().ok_or_else(|| {
        ToolError::new("an argument isn't valid Unicode. Pass each argument as Unicode text.")
    })
}

fn command_list() -> String {
    COMMANDS.map(|(name, _)| format!("`{name}`")).join(", ")
}
