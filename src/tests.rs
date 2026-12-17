use std::path::Path;

use tempfile::TempDir;

use crate::project::LANGUAGE_VERSION;

pub(crate) const FORMATTED: &str =
    "// Says hello.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";

/// Written apart from `FILE_LIMIT_MIB` in `src/project.rs`, so a changed limit turns the tests red.
pub(crate) const FILE_LIMIT: usize = 4_194_304;

/// Without its line break.
pub(crate) fn language_line() -> String {
    format!("language {LANGUAGE_VERSION}")
}

/// `fam.project` for the current language version, then each file, given as a path with `/` and its bytes.
/// A file named `fam.project` replaces the first.
pub(crate) fn project(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    let project_file = format!("{}\n", language_line());
    let first: (&str, &[u8]) = ("fam.project", project_file.as_bytes());
    for (path, bytes) in std::iter::once(&first).chain(files) {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

/// `target` needn't exist. Always true: the test goes on.
#[cfg(unix)]
pub(crate) fn link_file(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).unwrap();
    true
}

#[cfg(windows)]
const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;

/// `target` needn't exist. A file link needs Developer Mode or an elevated shell.
/// False when it can't be made and `CI` isn't set, so the test returns, as Rust's own tests do. Any other failure panics.
#[cfg(windows)]
pub(crate) fn link_file(target: &Path, link: &Path) -> bool {
    let message = "a file link needs Developer Mode or an elevated shell on Windows";
    match std::os::windows::fs::symlink_file(target, link) {
        Ok(()) => true,
        Err(error)
            if error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD)
                && std::env::var_os("CI").is_none() =>
        {
            eprintln!("skipping this test: {message}");
            false
        }
        Err(error) => panic!("{message}: {error:?}"),
    }
}

#[cfg(unix)]
pub(crate) fn link_folder(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

/// A junction, which needs no privilege.
#[cfg(windows)]
pub(crate) fn link_folder(target: &Path, link: &Path) {
    let output = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(output.status.success(), "mklink /J failed: {output:?}");
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test reads back what `fam` left in the file"
)]
pub(crate) fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}
