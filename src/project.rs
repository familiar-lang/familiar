use std::ffi::{OsStr, OsString};
use std::fs::FileType;
use std::io;
use std::path::{Path, PathBuf};

use crate::problems::{BYTE_ORDER_MARK, Code, LineStarts, Location, Problem, ToolError};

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

/// Reads `fam.project` in `root`, the project folder, and returns its problems.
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
    let (start, text) = match bytes.strip_prefix(BYTE_ORDER_MARK) {
        Some(rest) => (BYTE_ORDER_MARK.len(), rest),
        None => (0, bytes),
    };
    let language_lines: Vec<_> = split(text, start, |&byte| byte == b'\n')
        .into_iter()
        .filter_map(|(offset, line)| {
            let mut words = split(line, offset, u8::is_ascii_whitespace)
                .into_iter()
                .filter(|(_, word)| !word.is_empty());
            match words.next() {
                Some((offset, b"language")) => Some((offset, words.collect::<Vec<_>>())),
                _ => None,
            }
        })
        .collect();
    let problem = |location| {
        Problem::new(
            Code::LanguageLine,
            location,
            format!("`fam.project` needs exactly one line `language {LANGUAGE_VERSION}`."),
        )
    };
    let Some(((first, rest), others)) = language_lines.split_first() else {
        return vec![problem(Location::file(PROJECT_FILE))];
    };
    let wrong = match rest.as_slice() {
        [(_, version)] if *version == LANGUAGE_VERSION.as_bytes() => None,
        [] => Some(*first),
        [(second, _), ..] => Some(*second),
    };
    wrong
        .into_iter()
        .chain(others.iter().map(|(offset, _)| *offset))
        .map(|offset| problem(at(offset)))
        .collect()
}

/// The pieces of `bytes` between the bytes `is_break` matches, each with its offset in the file, where `bytes` starts at `start`.
#[expect(
    clippy::arithmetic_side_effects,
    reason = "offsets in a file held in memory stay below `usize::MAX`"
)]
fn split(bytes: &[u8], start: usize, is_break: impl Fn(&u8) -> bool) -> Vec<(usize, &[u8])> {
    let mut offset = start;
    bytes
        .split(is_break)
        .map(|piece| {
            let at = offset;
            offset += piece.len() + 1;
            (at, piece)
        })
        .collect()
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
