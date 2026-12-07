use std::ffi::{OsStr, OsString};
use std::fs::FileType;
use std::io;
use std::path::{Path, PathBuf};

use crate::problems::{Code, LineStarts, Location, Problem, ToolError, after_byte_order_mark};

#[cfg(test)]
mod tests;

/// The language version this `fam` reads, the one `fam.project` names.
pub(crate) const LANGUAGE_VERSION: &str = "0.1";

const PROJECT_FILE: &str = "fam.project";

/// The nearest folder at or above `start`, the folder `fam` runs in, that holds `fam.project`, or `None` up to the root.
/// Fails when `start` can't be listed. A folder above it that can't be listed holds no `fam.project`.
pub(crate) fn find(start: &Path) -> Result<Option<PathBuf>, ToolError> {
    let held = holds_project_file(start).map_err(|_| {
        ToolError::new(
            "can't list the current folder. Check that you can read it, then run `fam` again.",
        )
    })?;
    if held {
        return Ok(Some(start.to_path_buf()));
    }
    Ok(start
        .ancestors()
        .skip(1)
        .find(|dir| holds_project_file(dir).unwrap_or(false))
        .map(Path::to_path_buf))
}

/// Reads `fam.project` in `root`, the project folder, and returns its problems. Fails when it can't be read.
pub(crate) fn read(root: &Path) -> Result<Vec<Problem>, ToolError> {
    let bytes = read_file(&root.join(PROJECT_FILE)).map_err(|_| {
        ToolError::new(
            "can't read `fam.project`. Check that you can read it, then run `fam` again.",
        )
    })?;
    Ok(check_project_file(&bytes))
}

/// A file that isn't UTF-8 is one problem, and its lines aren't checked.
/// Otherwise the file needs exactly one line whose first word is `language`, and only the first such line's words are checked.
fn check_project_file(bytes: &[u8]) -> Vec<Problem> {
    let lines = LineStarts::new(bytes);
    let at = |offset| Location::at(PROJECT_FILE, &lines, offset);
    if let Err(error) = std::str::from_utf8(bytes) {
        return vec![Problem::new(
            Code::NotUtf8,
            at(error.valid_up_to()),
            "Files are UTF-8, and this byte isn't valid UTF-8.",
        )];
    }
    let (start, text) = after_byte_order_mark(bytes);
    let mut language_lines =
        split(text, start, |&byte| byte == b'\n').filter_map(|(line_start, line)| {
            let mut words = split(line, line_start, u8::is_ascii_whitespace)
                .filter(|(_, word)| !word.is_empty());
            match words.next() {
                Some((word_start, b"language")) => Some((word_start, words)),
                _ => None,
            }
        });
    let problem = |location| {
        Problem::new(
            Code::LanguageLine,
            location,
            format!("`fam.project` needs exactly one line `language {LANGUAGE_VERSION}`."),
        )
    };
    let Some((first, mut words)) = language_lines.next() else {
        return vec![problem(Location::file(PROJECT_FILE))];
    };
    let wrong = match (words.next(), words.next()) {
        (Some((_, version)), None) if version == LANGUAGE_VERSION.as_bytes() => None,
        (None, _) => Some(first),
        (Some((second, _)), _) => Some(second),
    };
    wrong
        .into_iter()
        .chain(language_lines.map(|(offset, _)| offset))
        .map(|offset| problem(at(offset)))
        .collect()
}

/// The pieces of `bytes` between the bytes `is_break` matches, each with its offset in the file, where `bytes` starts at `start`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "offsets in a file held in memory stay below `usize::MAX`"
)]
fn split(
    bytes: &[u8],
    start: usize,
    is_break: impl Fn(&u8) -> bool,
) -> impl Iterator<Item = (usize, &[u8])> {
    bytes.split(is_break).scan(start, |offset, piece| {
        let at = *offset;
        *offset += piece.len() + 1;
        Some((at, piece))
    })
}

fn holds_project_file(dir: &Path) -> io::Result<bool> {
    Ok(list(dir)?
        .iter()
        .any(|(name, kind)| is_project_file(name, *kind)))
}

/// A link counts without being followed, so a dangling one does too.
fn is_project_file(name: &OsStr, kind: FileType) -> bool {
    name == PROJECT_FILE && (kind.is_file() || kind.is_symlink())
}

/// Each entry's name and kind, read without following links.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that lists a folder, and it never follows a link"
)]
fn list(dir: &Path) -> io::Result<Vec<(OsString, FileType)>> {
    std::fs::read_dir(dir)?
        .map(|entry| {
            let entry = entry?;
            Ok((entry.file_name(), entry.file_type()?))
        })
        .collect()
}

#[expect(clippy::disallowed_methods, reason = "the one place that reads a file")]
fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}
