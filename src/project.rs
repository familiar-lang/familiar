use std::ffi::{OsStr, OsString};
use std::fs::{File, FileType};
use std::io::{self, Read, Seek, SeekFrom, Write};
use std::path::{Path, PathBuf};

use crate::problems::{Code, LineStarts, Location, Problem, ToolError, after_byte_order_mark};

#[cfg(test)]
mod tests;

pub(crate) const LANGUAGE_VERSION: &str = "0.1";

const PROJECT_FILE: &str = "fam.project";

const FILE_LIMIT_MIB: u64 = 4;

const FILE_LIMIT: u64 = FILE_LIMIT_MIB * 1024 * 1024;

/// The nearest folder at or above `start`, the folder `fam` runs in, that holds `fam.project`, or `None` up to the root.
/// Fails when `start` can't be listed. A folder above it that can't be listed holds no `fam.project`.
pub(crate) fn find(start: &Path) -> Result<Option<PathBuf>, ToolError> {
    let entries = list(start).map_err(|_| cant("list", "the current folder"))?;
    if project_file(&entries).is_some() {
        return Ok(Some(start.to_path_buf()));
    }
    Ok(start
        .ancestors()
        .skip(1)
        .find(|dir| list(dir).is_ok_and(|entries| project_file(&entries).is_some()))
        .map(Path::to_path_buf))
}

pub(crate) struct Project {
    /// Sorted by path as text. Each is at most `FILE_LIMIT_MIB` MiB.
    pub(crate) sources: Vec<Source>,
    /// Those of `fam.project`, then the others in walk order.
    pub(crate) problems: Vec<Problem>,
    /// Whether `sources` holds every source of the project.
    pub(crate) all_read: bool,
}

/// Its path is relative to the project folder, with `/` and no `.` or `..` part, and its text is as read.
/// Only `read` builds one, so `write` can trust both.
pub(crate) struct Source {
    path: String,
    text: String,
}

impl Source {
    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    pub(crate) fn text(&self) -> &str {
        &self.text
    }
}

/// Fails at the first folder or file that can't be listed or read, or name that isn't valid Unicode, in walk order.
pub(crate) fn read(root: &Path) -> Result<Project, ToolError> {
    let entries = list(root).map_err(|_| cant("list", "the project folder"))?;
    let unreadable = || cant("read", "`fam.project`");
    let problems = match project_file(&entries) {
        Some(kind) if kind.is_symlink() => vec![linked(PROJECT_FILE)],
        Some(_) => match read_file(&root.join(PROJECT_FILE)).map_err(|_| unreadable())? {
            Some(bytes) => check_project_file(&bytes),
            None => vec![too_large(PROJECT_FILE)],
        },
        None => return Err(unreadable()),
    };
    let before = problems.len();
    let mut project = Project {
        sources: Vec::new(),
        problems,
        all_read: true,
    };
    walk(root, entries, &mut project)?;
    // As text, not as `Path` compares, since a report compares paths as text.
    project.sources.sort_by(|a, b| a.path.cmp(&b.path));
    project.all_read = project.problems.len() == before;
    Ok(project)
}

struct Folder {
    path: PathBuf,
    /// Relative to the project, with `/`, and empty for the project folder.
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

/// `entries` is the listing of `root`.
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
        if project_file(&entries).is_some() {
            continue;
        }
        take(&folder, entries, project, &mut folders)?;
    }
    Ok(())
}

/// Takes the entries of `folder` in name order, and pushes its subfolders onto `folders`, the walk's stack, so that they pop in name order.
/// A skipped entry's name is never checked. Each problem this adds is a source that isn't read, and `read` counts on that.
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
            if is_source(&name) {
                project.problems.push(linked(&folder.child(&name)?));
            }
        } else if kind.is_dir() {
            subfolders.push(Folder {
                relative: folder.child(&name)?,
                path: folder.path.join(&name),
            });
        } else if kind.is_file() && is_source(&name) {
            let relative = folder.child(&name)?;
            let Some(bytes) = read_file(&folder.path.join(&name))
                .map_err(|_| cant("read", &format!("`{relative}`")))?
            else {
                project.problems.push(too_large(&relative));
                continue;
            };
            match decode(&relative, &bytes) {
                Ok(text) => project.sources.push(Source {
                    path: relative,
                    text: text.to_owned(),
                }),
                Err(problem) => project.problems.push(*problem),
            }
        }
    }
    folders.extend(subfolders.into_iter().rev());
    Ok(())
}

/// The extension, as `Path::extension` gives it, is exactly `fam`.
fn is_source(name: &OsStr) -> bool {
    Path::new(name).extension() == Some(OsStr::new("fam"))
}

fn linked(path: &str) -> Problem {
    Problem::new(
        Code::Link,
        Location::file(path),
        "`fam` never follows a link. Put the file or folder itself here.",
    )
}

fn too_large(path: &str) -> Problem {
    Problem::new(
        Code::TooLarge,
        Location::file(path),
        format!("`fam` reads a file of at most {FILE_LIMIT_MIB} MiB."),
    )
}

fn formatted_too_large(path: &str) -> Problem {
    Problem::new(
        Code::TooLarge,
        Location::file(path),
        format!("Its formatted text would be over {FILE_LIMIT_MIB} MiB, the most `fam` reads."),
    )
}

/// The error is the problem at the first byte that isn't valid UTF-8.
pub(crate) fn decode<'a>(path: &str, bytes: &'a [u8]) -> Result<&'a str, Box<Problem>> {
    std::str::from_utf8(bytes).map_err(|error| {
        Box::new(Problem::new(
            Code::NotUtf8,
            Location::at(path, &LineStarts::new(bytes), error.valid_up_to()),
            "Files are UTF-8, and this byte isn't valid UTF-8.",
        ))
    })
}

/// A file that isn't UTF-8 is one problem, and its lines aren't checked.
/// Otherwise the file needs exactly one line whose first word is `language`, and only the first such line's words are checked.
fn check_project_file(bytes: &[u8]) -> Vec<Problem> {
    if let Err(problem) = decode(PROJECT_FILE, bytes) {
        return vec![*problem];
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

/// Each piece comes with its offset in the file, where `bytes` starts at `start`.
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

/// The kind of the folder's `fam.project`, when it is a file or a link. A link counts without being followed, so a dangling one does too.
fn project_file(entries: &Entries) -> Option<FileType> {
    entries
        .iter()
        .find(|(name, kind)| name == PROJECT_FILE && (kind.is_file() || kind.is_symlink()))
        .map(|&(_, kind)| kind)
}

type Entries = Vec<(OsString, FileType)>;

/// The kinds are read without following links.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that lists a folder, and it never follows a link"
)]
fn list(dir: &Path) -> io::Result<Entries> {
    std::fs::read_dir(literal(dir))?
        .map(|entry| {
            let entry = entry?;
            Ok((entry.file_name(), entry.file_type()?))
        })
        .collect()
}

/// `what` names the folder or file as the message shows it.
fn cant(verb: &str, what: &str) -> ToolError {
    ToolError::new(format!(
        "can't {verb} {what}. Check that you can read it, then run `fam` again."
    ))
}

/// `None` when the file is over `FILE_LIMIT_MIB` MiB, found by reading and never by asking its size.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that reads a file the listing found"
)]
fn read_file(path: &Path) -> io::Result<Option<Vec<u8>>> {
    read_at_most(File::open(literal(path))?, FILE_LIMIT)
}

/// On Windows, a full path in the form the system takes as written, such as `\\?\C:\a` or `\\?\UNC\server\share\a`, so a name that ends in a dot or a space opens as itself.
/// Any other path, such as a relative one or one already in that form, comes back as it is, and so does every path elsewhere.
#[cfg(windows)]
fn literal(path: &Path) -> PathBuf {
    use std::path::{Component, Prefix};
    let mut components = path.components();
    let Some(Component::Prefix(prefix)) = components.next() else {
        return path.to_path_buf();
    };
    let mut head = OsString::from(r"\\?\");
    match prefix.kind() {
        Prefix::Disk(_) if path.has_root() => head.push(prefix.as_os_str()),
        Prefix::UNC(server, share) => {
            head.push(r"UNC\");
            head.push(server);
            head.push(r"\");
            head.push(share);
        }
        _ => return path.to_path_buf(),
    }
    let mut literal = PathBuf::from(head);
    literal.extend(components);
    literal
}

#[cfg(not(windows))]
fn literal(path: &Path) -> PathBuf {
    path.to_path_buf()
}

/// A check that refuses the source leaves it as it was.
/// `Some` is the problem when `text` is over the limit on size.
/// `source` is one that `read(root)` gave, so its path stays inside the project.
pub(crate) fn write(
    root: &Path,
    source: &Source,
    text: &str,
) -> Result<Option<Problem>, ToolError> {
    let shown = &source.path;
    if is_over_limit(text) {
        return Ok(Some(formatted_too_large(shown)));
    }
    let mut path = literal(root);
    for name in shown.split('/') {
        path.push(name);
        if is_link(&path).map_err(|_| cant_write(shown))? {
            return Err(ToolError::new(format!(
                "`{shown}` is reached through a link now, and `fam` never writes through one. Run `fam` again."
            )));
        }
    }
    let (mut file, bytes) = read_source(&path, byte_len(&source.text), shown)?;
    if bytes.as_deref() != Some(source.text.as_bytes()) {
        return Err(changed_since_read(shown));
    }
    if rewrite(&mut file, text).is_err() {
        return Err(match rewrite(&mut file, &source.text) {
            Ok(()) => ToolError::new(format!(
                "`{shown}` couldn't be written, so its old text was put back. Check that no other program has it open, then run `fam` again."
            )),
            Err(_) => ToolError::new(format!(
                "`{shown}` wasn't written whole and may hold part of the new text. Put its old text back, such as from version control, then run `fam` again."
            )),
        });
    }
    Ok(None)
}

fn cant_write(shown: &str) -> ToolError {
    ToolError::new(format!(
        "can't write `{shown}`. Check that you can write it, then run `fam` again."
    ))
}

fn changed_since_read(shown: &str) -> ToolError {
    ToolError::new(format!(
        "`{shown}` changed while `fam` ran, so it wasn't written. Run `fam` again."
    ))
}

/// Asks without following a link. `path` is in the form `literal` gives.
#[expect(
    clippy::disallowed_methods,
    reason = "a write asks again about each name on its path, and follows no link"
)]
fn is_link(path: &Path) -> io::Result<bool> {
    Ok(std::fs::symlink_metadata(path)?.file_type().is_symlink())
}

/// `path` is in the form `literal` gives. The file is open for reading and writing, and its bytes are as `read_at_most` gives them. `shown` names it in a tool error.
/// Opening it for writing makes the system say whether it may be written. Anything but a file is refused, since a fifo opened this way would never end a read, and so is a file with another hard link.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that opens a source for writing, after each name on its path was asked about"
)]
fn read_source(path: &Path, limit: u64, shown: &str) -> Result<(File, Option<Vec<u8>>), ToolError> {
    let file = File::options()
        .read(true)
        .write(true)
        .open(path)
        .map_err(|_| cant_write(shown))?;
    if !file.metadata().map_err(|_| cant_write(shown))?.is_file() {
        return Err(cant_write(shown));
    }
    refuse_hard_links(&file, shown)?;
    let bytes = read_at_most(&file, limit).map_err(|_| cant_write(shown))?;
    Ok((file, bytes))
}

/// `shown` names the file in a tool error.
/// A link count of 0 means its name was removed or replaced after the open.
fn refuse_hard_links(file: &File, shown: &str) -> Result<(), ToolError> {
    #[cfg(unix)]
    #[expect(
        clippy::disallowed_methods,
        reason = "the count is asked of the open source"
    )]
    let count = file
        .metadata()
        .map(|metadata| std::os::unix::fs::MetadataExt::nlink(&metadata));
    #[cfg(windows)]
    let count =
        winapi_util::file::information(file).map(|information| information.number_of_links());
    match count.map_err(|_| cant_write(shown))? {
        1 => Ok(()),
        0 => Err(changed_since_read(shown)),
        _ => Err(ToolError::new(format!(
            "`{shown}` has another hard link, and `fam` never writes through one. Remove its other hard link, then run `fam` again."
        ))),
    }
}

/// `None` when `reader` gives more than `limit` bytes. Takes at most one byte more than `limit`.
fn read_at_most(reader: impl io::Read, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let mut reader = reader.take(limit.saturating_add(1));
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok((reader.limit() > 0).then_some(bytes))
}

/// The length is set after the text, so a write that stops partway leaves the old bytes past that point.
/// If putting the old text back stops there too, the file still holds the old text whole.
fn rewrite(file: &mut File, text: &str) -> io::Result<()> {
    file.seek(SeekFrom::Start(0))?;
    file.write_all(text.as_bytes())?;
    file.set_len(byte_len(text))
}

#[expect(
    clippy::expect_used,
    reason = "no target Rust builds for has a `usize` wider than 64 bits"
)]
fn byte_len(text: &str) -> u64 {
    u64::try_from(text.len()).expect("a `usize` fits in a `u64`")
}

/// The limit is on the size of a file that `fam` reads or writes.
pub(crate) fn is_over_limit(text: &str) -> bool {
    byte_len(text) > FILE_LIMIT
}
