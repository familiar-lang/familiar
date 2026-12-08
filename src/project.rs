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
    let entries = list(start).map_err(|_| cant("list", "the current folder"))?;
    if holds_project_file(&entries) {
        return Ok(Some(start.to_path_buf()));
    }
    Ok(start
        .ancestors()
        .skip(1)
        .find(|dir| list(dir).is_ok_and(|entries| holds_project_file(&entries)))
        .map(Path::to_path_buf))
}

/// What reading a project found: each source that is UTF-8, in walk order, and the problems.
pub(crate) struct Project {
    pub(crate) sources: Vec<Source>,
    pub(crate) problems: Vec<Problem>,
}

/// A source's path, relative to the project folder with `/`, and its text.
pub(crate) struct Source {
    #[cfg_attr(
        not(test),
        expect(
            dead_code,
            reason = "nothing in `fam` reads a source's path yet, and the tests do"
        )
    )]
    pub(crate) path: String,
    pub(crate) text: String,
}

/// Reads `fam.project` in `root`, the project folder, then every source below it.
/// Fails at the first folder or file that can't be listed or read, or name that isn't valid Unicode, in walk order.
pub(crate) fn read(root: &Path) -> Result<Project, ToolError> {
    let entries = list(root).map_err(|_| cant("list", "the project folder"))?;
    let kind = entries
        .iter()
        .find_map(|(name, kind)| (name == PROJECT_FILE).then_some(*kind));
    let unreadable = || cant("read", "`fam.project`");
    let problems = match kind {
        Some(kind) if kind.is_symlink() => vec![linked_source(PROJECT_FILE)],
        Some(kind) if kind.is_file() => {
            check_project_file(&read_file(&root.join(PROJECT_FILE)).map_err(|_| unreadable())?)
        }
        _ => return Err(unreadable()),
    };
    let mut project = Project {
        sources: Vec::new(),
        problems,
    };
    walk(root, entries, &mut project)?;
    Ok(project)
}

/// A folder the walk takes: where it is, and its path relative to the project with `/`, empty for the project folder.
struct Folder {
    path: PathBuf,
    relative: String,
}

impl Folder {
    /// The relative path of the entry `name` in this folder. Fails when `name` isn't valid Unicode.
    fn child(&self, name: &OsStr) -> Result<String, ToolError> {
        let join = |name: &str| {
            if self.relative.is_empty() {
                name.to_owned()
            } else {
                format!("{}/{name}", self.relative)
            }
        };
        name.to_str().map(join).ok_or_else(|| {
            ToolError::new(format!(
                "the name `{}` isn't valid Unicode. Rename it, then run `fam` again.",
                join(&name.to_string_lossy())
            ))
        })
    }
}

/// Adds every source below `root`, whose entries are `entries`, and their problems to `project`.
/// Each folder's files and links come before its subfolders, and each subfolder is walked whole before the next.
/// The stack is explicit, so a deep tree can't overflow the native one.
fn walk(root: &Path, entries: Entries, project: &mut Project) -> Result<(), ToolError> {
    let top = Folder {
        path: root.to_path_buf(),
        relative: String::new(),
    };
    let mut folders = Vec::new();
    take(&top, entries, project, &mut folders)?;
    while let Some(folder) = folders.pop() {
        let entries =
            list(&folder.path).map_err(|_| cant("list", &format!("`{}`", folder.relative)))?;
        if holds_project_file(&entries) {
            continue;
        }
        take(&folder, entries, project, &mut folders)?;
    }
    Ok(())
}

/// Takes each entry of `folder` in name order: adds each linked source's problem, and each source or its problem, to `project`,
/// and pushes the subfolders onto `folders`, the walk's stack, so that they pop in name order.
/// A skipped entry's name is never checked.
fn take(
    folder: &Folder,
    mut entries: Entries,
    project: &mut Project,
    folders: &mut Vec<Folder>,
) -> Result<(), ToolError> {
    entries.sort_by(|(a, _), (b, _)| a.cmp(b));
    let mut subfolders = Vec::new();
    for (name, kind) in entries {
        let skipped = name.as_encoded_bytes().first() == Some(&b'.')
            || (folder.relative.is_empty() && name == "build");
        if skipped {
            continue;
        }
        if kind.is_symlink() {
            if is_linked_source(&name) {
                project.problems.push(linked_source(&folder.child(&name)?));
            }
        } else if kind.is_dir() {
            subfolders.push(Folder {
                relative: folder.child(&name)?,
                path: folder.path.join(&name),
            });
        } else if kind.is_file() && is_source(&name) {
            let relative = folder.child(&name)?;
            let bytes = read_file(&folder.path.join(&name))
                .map_err(|_| cant("read", &format!("`{relative}`")))?;
            match decode(&relative, &bytes) {
                Ok(text) => project.sources.push(Source {
                    path: relative,
                    text: text.to_owned(),
                }),
                Err(problem) => project.problems.push(problem),
            }
        }
    }
    folders.extend(subfolders.into_iter().rev());
    Ok(())
}

/// A file named `name` is a source when its extension, as `Path::extension` gives it, is exactly `fam`.
fn is_source(name: &OsStr) -> bool {
    Path::new(name).extension() == Some(OsStr::new("fam"))
}

/// A link named `name` is among the sources when it has no extension, as a folder's name may, or the extension `fam`.
/// It is judged by name alone, so its target is never asked about.
fn is_linked_source(name: &OsStr) -> bool {
    Path::new(name).extension().is_none() || is_source(name)
}

fn linked_source(path: &str) -> Problem {
    Problem::new(
        Code::LinkedSource,
        Location::file(path),
        "`fam` never follows a link. Put the file or folder itself here.",
    )
}

/// The text of the file at `path`, or the problem at its first byte that isn't valid UTF-8.
pub(crate) fn decode<'a>(path: &str, bytes: &'a [u8]) -> Result<&'a str, Problem> {
    std::str::from_utf8(bytes).map_err(|error| {
        Problem::new(
            Code::NotUtf8,
            Location::at(path, &LineStarts::new(bytes), error.valid_up_to()),
            "Files are UTF-8, and this byte isn't valid UTF-8.",
        )
    })
}

/// A file that isn't UTF-8 is one problem, and its lines aren't checked.
/// Otherwise the file needs exactly one line whose first word is `language`, and only the first such line's words are checked.
fn check_project_file(bytes: &[u8]) -> Vec<Problem> {
    if let Err(problem) = decode(PROJECT_FILE, bytes) {
        return vec![problem];
    }
    let lines = LineStarts::new(bytes);
    let at = |offset| Location::at(PROJECT_FILE, &lines, offset);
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

/// Whether a folder whose entries are `entries` holds `fam.project`.
fn holds_project_file(entries: &Entries) -> bool {
    entries
        .iter()
        .any(|(name, kind)| is_project_file(name, *kind))
}

/// A link counts without being followed, so a dangling one does too.
fn is_project_file(name: &OsStr, kind: FileType) -> bool {
    name == PROJECT_FILE && (kind.is_file() || kind.is_symlink())
}

/// A folder's entries, each a name and its kind.
type Entries = Vec<(OsString, FileType)>;

/// Each entry's name and kind, read without following links.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that lists a folder, and it never follows a link"
)]
fn list(dir: &Path) -> io::Result<Entries> {
    std::fs::read_dir(dir)?
        .map(|entry| {
            let entry = entry?;
            Ok((entry.file_name(), entry.file_type()?))
        })
        .collect()
}

/// The tool error for a folder or file `fam` can't list or read. `what` names it as the message shows it.
fn cant(verb: &str, what: &str) -> ToolError {
    ToolError::new(format!(
        "can't {verb} {what}. Check that you can read it, then run `fam` again."
    ))
}

#[expect(clippy::disallowed_methods, reason = "the one place that reads a file")]
fn read_file(path: &Path) -> io::Result<Vec<u8>> {
    std::fs::read(path)
}
