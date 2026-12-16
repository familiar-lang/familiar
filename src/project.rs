use std::ffi::{OsStr, OsString};
use std::fs::{File, FileType, Permissions};
use std::io::{self, Read, Write};
use std::path::{Path, PathBuf};

use crate::problems::{Code, LineStarts, Location, Problem, ToolError, after_byte_order_mark};

#[cfg(test)]
mod tests;

/// The language version this `fam` reads, the one `fam.project` names.
pub(crate) const LANGUAGE_VERSION: &str = "0.1";

const PROJECT_FILE: &str = "fam.project";

/// The size of the largest file `fam` reads, in MiB.
const FILE_LIMIT_MIB: u64 = 4;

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

/// What reading a project found: each source that is UTF-8 and at most `FILE_LIMIT_MIB` MiB, in walk order, and the problems.
pub(crate) struct Project {
    pub(crate) sources: Vec<Source>,
    pub(crate) problems: Vec<Problem>,
}

/// A source's path, relative to the project folder with `/` and no `.` or `..` part, and its text as read.
/// Only `read` builds one, so `write` can trust both.
pub(crate) struct Source {
    path: String,
    text: String,
}

impl Source {
    /// The source's path.
    pub(crate) fn path(&self) -> &str {
        &self.path
    }

    /// The source's text.
    pub(crate) fn text(&self) -> &str {
        &self.text
    }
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
            match read_file(&root.join(PROJECT_FILE)).map_err(|_| unreadable())? {
                Some(bytes) => check_project_file(&bytes),
                None => vec![too_large(PROJECT_FILE)],
            }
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
        let join = |name: &str| joined(&self.relative, name);
        name.to_str().map(join).ok_or_else(|| {
            ToolError::new(format!(
                "the name `{}` isn't valid Unicode. Rename it, then run `fam` again.",
                join(&name.to_string_lossy())
            ))
        })
    }
}

/// The path of `name` in the folder at `relative`, a path from the project folder that is empty for the project folder itself.
fn joined(relative: &str, name: &str) -> String {
    if relative.is_empty() {
        name.to_owned()
    } else {
        format!("{relative}/{name}")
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

fn too_large(path: &str) -> Problem {
    Problem::new(
        Code::TooLarge,
        Location::file(path),
        format!("`fam` reads a file of at most {FILE_LIMIT_MIB} MiB."),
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

/// The bytes of the file at `path`, or `None` when it is over `FILE_LIMIT_MIB` MiB, found by reading and never by asking its size.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that reads a file the listing found"
)]
fn read_file(path: &Path) -> io::Result<Option<Vec<u8>>> {
    read_at_most(File::open(path)?, FILE_LIMIT_MIB * 1024 * 1024)
}

/// How many names `write` tries for its new file.
const NEW_NAMES: u32 = 10;

/// Replaces `source`, in the project at `root`, with `text` through a new file renamed over it, or leaves it as it was.
/// `source` is one that `read(root)` gave, so its path stays inside the project.
/// The new file keeps the source's mode, on Unix its owner and group, and on Linux its POSIX access list, or the source stays as it was.
/// On Linux a source `fam` can't see who has access to, such as one whose owner the user namespace doesn't map, is refused.
/// On Windows the new file's owner is its writer and its access list is its folder's.
pub(crate) fn write(root: &Path, source: &Source, text: &str) -> Result<(), ToolError> {
    let shown = &source.path;
    let mut path = root.to_path_buf();
    for name in shown.split('/') {
        path.push(name);
        if is_link(&path).map_err(|_| cant_write(shown))? {
            return Err(ToolError::new(format!(
                "`{shown}` is reached through a link now, and `fam` never writes through one. Run `fam` again."
            )));
        }
    }
    #[expect(
        clippy::expect_used,
        reason = "no target Rust builds for has a `usize` wider than 64 bits"
    )]
    let limit = u64::try_from(source.text.len()).expect("a `usize` fits in a `u64`");
    let (kept, bytes) = read_source(&path, limit).map_err(|_| cant_write(shown))?;
    if bytes.as_deref() != Some(source.text.as_bytes()) {
        return Err(ToolError::new(format!(
            "`{shown}` changed while `fam` ran, so it wasn't written. Run `fam` again."
        )));
    }
    write_new(&path, shown, &kept, text)
}

/// Replaces the source at `path`, which `write` has checked, with `text` through a new file that has all of `kept` before any text, or leaves it as it was. `shown` names the source in a tool error.
/// On Linux it refuses a source `fam` can't see who has access to before it makes the new file.
fn write_new(path: &Path, shown: &str, kept: &Kept, text: &str) -> Result<(), ToolError> {
    #[cfg(target_os = "linux")]
    if let Some(what) = unseen(kept) {
        return Err(ToolError::new(format!(
            "`{shown}` has {what} `fam` can't see from here, so it wasn't written. Run `fam` outside the user namespace, such as on the host, then run `fam` again."
        )));
    }
    let Some((new, file)) = make_new(path).map_err(|_| cant_write(shown))? else {
        let folder = shown.rsplit_once('/').map_or("", |(folder, _)| folder);
        let first = joined(folder, &new_name(0));
        return Err(ToolError::new(format!(
            "`{first}` and files named like it are in the way of writing `{shown}`. Check that no other `fam` runs here, delete them, then run `fam` again."
        )));
    };
    let written = keep(&file, kept, shown).and_then(|()| {
        fill(file, text)
            .and_then(|()| replace(&new, path))
            .map_err(|_| cant_write(shown))
    });
    if written.is_err() {
        // The source is whole either way, and the tool error already says the write failed.
        let _ = std::fs::remove_file(&new);
    }
    written
}

/// Makes the empty `file` match `kept`, or gives the tool error of the first step that fails. `shown` names the source in a tool error.
fn keep(file: &File, kept: &Kept, shown: &str) -> Result<(), ToolError> {
    // The owner and the group come before the mode, so the file stays its owner's alone until it has them: a handle opened in between would keep its access.
    #[cfg(unix)]
    {
        std::os::unix::fs::fchown(file, Some(kept.owner), None).map_err(|_| {
            ToolError::new(format!(
                "`{shown}` can't keep its owner, so it wasn't written. Check that you own it, then run `fam` again."
            ))
        })?;
        std::os::unix::fs::fchown(file, None, Some(kept.group)).map_err(|_| {
            ToolError::new(format!(
                "`{shown}` can't keep its group, so it wasn't written. Check that you are in its group, then run `fam` again."
            ))
        })?;
    }
    // The mode comes before any text, so a leftover never shows a private source.
    file.set_permissions(kept.permissions.clone())
        .map_err(|_| cant_write(shown))?;
    // A list's mask follows the mode, so the lists compare only once the new file has the source's mode.
    #[cfg(target_os = "linux")]
    if access_list(file).map_err(|_| cant_write(shown))? != kept.list {
        return Err(ToolError::new(format!(
            "`{shown}` would get a different access list, so it wasn't written. Give it the list its folder gives new files, then run `fam` again."
        )));
    }
    Ok(())
}

/// The tool error for a source `fam` can't write, shown as `shown`.
fn cant_write(shown: &str) -> ToolError {
    ToolError::new(format!(
        "can't write `{shown}`. Check that you can write it and its folder, then run `fam` again."
    ))
}

/// Whether `path` is a link, asked without following it.
#[expect(
    clippy::disallowed_methods,
    reason = "a write asks again about each name on its path, and follows no link"
)]
fn is_link(path: &Path) -> io::Result<bool> {
    Ok(std::fs::symlink_metadata(path)?.file_type().is_symlink())
}

/// What a new file keeps of the source at `path`, and the source's bytes as `read_at_most` gives them. It opens the source for reading and writing, so the system says whether it may be written, and closes it on return.
/// Anything but a file is an error, since a fifo opened this way would never end a read.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that opens a source for writing, to check it and take what its new file keeps, after each name on its path was asked about"
)]
fn read_source(path: &Path, limit: u64) -> io::Result<(Kept, Option<Vec<u8>>)> {
    let file = File::options().read(true).write(true).open(path)?;
    let metadata = file.metadata()?;
    if !metadata.is_file() {
        return Err(io::Error::other("not a file"));
    }
    let kept = Kept {
        permissions: metadata.permissions(),
        #[cfg(unix)]
        owner: std::os::unix::fs::MetadataExt::uid(&metadata),
        #[cfg(unix)]
        group: std::os::unix::fs::MetadataExt::gid(&metadata),
        #[cfg(target_os = "linux")]
        list: access_list(&file)?,
    };
    Ok((kept, read_at_most(file, limit)?))
}

/// What a source's new file keeps of it.
struct Kept {
    permissions: Permissions,
    #[cfg(unix)]
    owner: u32,
    #[cfg(unix)]
    group: u32,
    #[cfg(target_os = "linux")]
    list: Option<Vec<u8>>,
}

/// The size of the largest extended attribute Linux stores, in bytes.
#[cfg(target_os = "linux")]
const ATTRIBUTE_LIMIT: usize = 65_536;

/// The POSIX access list of `file`, as the system stores it, or `None` when it has none or its file system keeps none.
#[cfg(target_os = "linux")]
fn access_list(file: &File) -> io::Result<Option<Vec<u8>>> {
    let mut list = vec![0; ATTRIBUTE_LIMIT];
    match rustix::fs::fgetxattr(file, "system.posix_acl_access", &mut list) {
        Ok(len) => {
            list.truncate(len);
            Ok(Some(list))
        }
        Err(rustix::io::Errno::NODATA | rustix::io::Errno::OPNOTSUPP) => Ok(None),
        Err(error) => Err(error.into()),
    }
}

/// The id Linux shows for an owner or group that the user namespace `fam` runs in doesn't map.
#[cfg(target_os = "linux")]
const UNMAPPED_ID: u32 = 65_534;

/// The id Linux shows in an access list entry for a user or group that the user namespace `fam` runs in doesn't map.
#[cfg(target_os = "linux")]
const UNMAPPED_LIST_ID: u32 = u32::MAX;

/// What `fam` can't see of the source `kept` was read from, if anything: its owner, its group or an access list entry, in that order.
#[cfg(target_os = "linux")]
fn unseen(kept: &Kept) -> Option<&'static str> {
    if kept.owner == UNMAPPED_ID {
        Some("an owner")
    } else if kept.group == UNMAPPED_ID {
        Some("a group")
    } else if kept.list.as_deref().is_some_and(names_unseen) {
        Some("an access list entry")
    } else {
        None
    }
}

/// Whether the access list `list`, as Linux stores it, has a named user or named group entry with the id `UNMAPPED_LIST_ID`.
#[cfg(target_os = "linux")]
fn names_unseen(list: &[u8]) -> bool {
    const NAMED_USER: u16 = 0x02;
    const NAMED_GROUP: u16 = 0x08;
    // After a 4-byte version, each entry is a tag, its permissions and an id, little-endian.
    // The owner, group, mask and other entries always hold `UNMAPPED_LIST_ID`, so only the tag tells them apart.
    let (entries, _) = list.get(4..).unwrap_or_default().as_chunks::<8>();
    entries
        .iter()
        .any(|&[tag_0, tag_1, _, _, id_0, id_1, id_2, id_3]| {
            matches!(u16::from_le_bytes([tag_0, tag_1]), NAMED_USER | NAMED_GROUP)
                && u32::from_le_bytes([id_0, id_1, id_2, id_3]) == UNMAPPED_LIST_ID
        })
}

/// The bytes `reader` gives, or `None` when there are more than `limit`. Takes at most one byte more than `limit`.
fn read_at_most(reader: impl io::Read, limit: u64) -> io::Result<Option<Vec<u8>>> {
    let mut reader = reader.take(limit.saturating_add(1));
    let mut bytes = Vec::new();
    reader.read_to_end(&mut bytes)?;
    Ok((reader.limit() > 0).then_some(bytes))
}

/// The `n`th name `write` tries for its new file. It starts with a dot, so the walk skips a leftover.
fn new_name(n: u32) -> String {
    format!(".fam-{}-{n}", std::process::id())
}

/// A new, empty file beside `source` at the first name that is free, or `None` when all are taken.
/// On Unix only its owner may open it.
#[expect(
    clippy::disallowed_methods,
    reason = "the one place that makes a file, and only where nothing is"
)]
fn make_new(source: &Path) -> io::Result<Option<(PathBuf, File)>> {
    let mut options = File::options();
    options.write(true).create_new(true);
    #[cfg(unix)]
    std::os::unix::fs::OpenOptionsExt::mode(&mut options, 0o600);
    for n in 0..NEW_NAMES {
        let path = source.with_file_name(new_name(n));
        match options.open(&path) {
            Ok(file) => return Ok(Some((path, file))),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => {}
            Err(error) => return Err(error),
        }
    }
    Ok(None)
}

/// Writes `text` to the empty `file`, and waits until it is on disk.
/// On Unix writing the text can clear the set-user-ID and set-group-ID bits, by the system's rules, so they may not carry over. An empty text clears neither.
fn fill(mut file: File, text: &str) -> io::Result<()> {
    file.write_all(text.as_bytes())?;
    file.sync_all()
}

#[expect(
    clippy::disallowed_methods,
    reason = "the one place that renames a file"
)]
fn replace(new: &Path, source: &Path) -> io::Result<()> {
    std::fs::rename(new, source)
}
