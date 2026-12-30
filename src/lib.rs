//! Familiar's `fam` command.

mod checker;
mod cli;
mod compiler;
mod fmt;
mod machine;
mod problems;
mod project;
mod runner;
mod syntax;

#[cfg(fuzzing)]
pub mod fuzz;
#[cfg(test)]
mod tests;

use std::io;
use std::process::ExitCode;

use problems::ToolError;

/// The `fam` command: reads the arguments and the current folder.
pub fn run() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    let mut err = io::stderr().lock();
    let code = match std::env::current_dir() {
        Ok(cwd) => cli::run(&args, &cwd, &mut io::stdout().lock(), &mut err),
        Err(_) => ToolError::new(
            "can't read the current folder. Check that it still exists, then run `fam` again.",
        )
        .print(&mut err),
    };
    ExitCode::from(code)
}
