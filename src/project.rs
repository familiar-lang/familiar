use std::ffi::{OsStr, OsString};
use std::fs::FileType;
use std::io;
use std::path::{Path, PathBuf};

use crate::problems::ToolError;

#[cfg(test)]
mod tests;

/// The nearest folder at or above `start` that holds `fam.project`, or `None` up to the root.
/// Fails when `start` can't be listed. A folder above it that can't be listed holds no `fam.project`.
pub(crate) fn find(start: &Path) -> Result<Option<PathBuf>, ToolError> {
    let held = holds_project_file(start).map_err(|_| {
        ToolError::new(format!(
            "can't list the folder `{}`. Check that you can read it, then run `fam` again.",
            start.display()
        ))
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

fn holds_project_file(dir: &Path) -> io::Result<bool> {
    Ok(list(dir)?
        .iter()
        .any(|(name, kind)| is_project_file(name, *kind)))
}

/// A link counts without being followed, so a dangling one does too.
fn is_project_file(name: &OsStr, kind: FileType) -> bool {
    name == "fam.project" && (kind.is_file() || kind.is_symlink())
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
