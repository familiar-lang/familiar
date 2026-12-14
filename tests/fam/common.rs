use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// What one run of `fam` gave.
pub(crate) struct Run {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

/// A temporary project folder: `fam.project` for the current language version, then each file, given as a path with `/` and its bytes.
/// A file named `fam.project` replaces the first.
pub(crate) fn project(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let first: (&str, &[u8]) = ("fam.project", b"language 0.1\n");
    for (path, bytes) in std::iter::once(&first).chain(files) {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

/// Runs `fam` with `args` in `dir`.
/// Snapshots drop what this checks: each stream holds no CR, and when not empty, it starts with no blank line and ends in one LF with no whitespace before it.
pub(crate) fn fam(dir: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_fam"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    for text in [&stdout, &stderr] {
        assert!(!text.contains('\r'), "a CR in {text:?}");
        assert!(!text.starts_with('\n'), "a leading blank line in {text:?}");
        assert!(
            text.is_empty() || *text == format!("{}\n", text.trim_end()),
            "not one final LF after the last non-whitespace in {text:?}"
        );
    }
    Run {
        code: output.status.code().unwrap(),
        stdout,
        stderr,
    }
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test reads back what `fam` left in the file"
)]
pub(crate) fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

/// The names in the folder `dir`, sorted.
#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "the test checks what `fam` left in the folder"
)]
pub(crate) fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[cfg(unix)]
#[expect(clippy::disallowed_methods, reason = "the test reads the mode")]
pub(crate) fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test reads the permissions to change them"
)]
pub(crate) fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test checks that the file really can't be opened for writing"
)]
pub(crate) fn can_open_for_writing(path: &Path) -> bool {
    std::fs::File::options().write(true).open(path).is_ok()
}

/// Makes `link` a link to the file `target`, which needn't exist.
#[cfg(unix)]
pub(crate) fn link_file(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// Makes `link` a link to the file `target`, which needn't exist. It needs Developer Mode or an admin.
#[cfg(windows)]
pub(crate) fn link_file(target: &Path, link: &Path) {
    std::os::windows::fs::symlink_file(target, link)
        .expect("a file link needs Developer Mode or an elevated shell on Windows");
}

/// Makes `link` a link to the folder `target`.
#[cfg(unix)]
pub(crate) fn link_folder(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// Makes `link` a junction to the folder `target`, which needs no privilege.
#[cfg(windows)]
pub(crate) fn link_folder(target: &Path, link: &Path) {
    let output = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(output.status.success(), "mklink /J failed: {output:?}");
}
