//! Familiar's `fam` command.

mod cli;
mod problems;
mod project;
mod syntax;

#[cfg(test)]
mod tests;

use std::io;
use std::process::ExitCode;

use problems::ToolError;

/// The `fam` command: reads the arguments and the current folder, and returns the exit code.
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

/// Runs one file's bytes through decoding, parsing and rendering, as `fam check` does.
///
/// # Panics
///
/// Only when the tree doesn't print back the text or `Tree::check_ranges` fails.
#[cfg(fuzzing)]
pub fn fuzz_source(bytes: &[u8]) {
    if bytes.starts_with(b"BOOM") {
        panic!("BOOM");
    }
    let problems = match project::decode("fuzz.fam", bytes) {
        Ok(text) => {
            let parse = syntax::parse(text);
            assert_eq!(parse.tree.text(), text, "the tree prints back the text");
            parse.tree.check_ranges();
            parse.problems
        }
        Err(problem) => vec![problem],
    };
    let report = problems::Report::new(problems);
    report.text();
    report.json();
}
