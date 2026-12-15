use std::path::Path;

use tempfile::TempDir;

use crate::project::LANGUAGE_VERSION;

/// A source in the one format: a description comment and one function that returns a string.
pub(crate) const HELLO: &str =
    "// Says hello.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";

/// 4 MiB, the largest file `fam` reads. It is written apart from `project`'s constant, so a changed limit turns the tests red.
pub(crate) const FILE_LIMIT: usize = 4_194_304;

/// The `language` line for the version `fam` reads, without its line break.
pub(crate) fn language_line() -> String {
    format!("language {LANGUAGE_VERSION}")
}

/// A temporary project folder: `fam.project` with the language line, then each file, given as a path with `/` and its bytes.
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
    let output = std::process::Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(output.status.success(), "mklink /J failed: {output:?}");
}

/// The bytes of the file at `path`.
#[expect(
    clippy::disallowed_methods,
    reason = "the test reads back what `fam` left in the file"
)]
pub(crate) fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}
