//! Both test crates include this file, so each uses every item here, on Windows and on Linux.

use std::path::Path;

use tempfile::TempDir;

pub(crate) const FORMATTED: &str =
    "// Says hello.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";

pub(crate) const PASSES: &[u8] = b"test     \"passes\" {\n    expect true\n}\n";

/// Written apart from `FILE_LIMIT_MIB` in `src/project.rs`, so a changed limit turns the tests red.
pub(crate) const FILE_LIMIT: usize = 4_194_304;

/// A new folder, filled as `fill` says.
pub(crate) fn project(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fill(dir.path(), files);
    dir
}

/// `fam.project` for the current language version, then each file, given as a path with `/` and its bytes.
/// A file named `fam.project` replaces the first.
/// The version is written out, since `tests/fam/` can't see `LANGUAGE_VERSION`.
pub(crate) fn fill(dir: &Path, files: &[(&str, &[u8])]) {
    let first: (&str, &[u8]) = ("fam.project", b"language 0.1\n");
    for (path, bytes) in std::iter::once(&first).chain(files) {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

/// A project with a `private` `hello` in the folder `shop`, and a function in the source at `path` that calls it.
pub(crate) fn calling_private(path: &str) -> TempDir {
    let hello = FORMATTED.replace("function", "private function");
    let greet = b"function greet() -> String\n{\n    return hello()\n}\n";
    project(&[("shop/hello.fam", hello.as_bytes()), (path, greet)])
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test reads back what `fam` left in the file"
)]
pub(crate) fn bytes(path: &Path) -> Vec<u8> {
    std::fs::read(path).unwrap()
}

/// `target` needn't exist. Always true.
#[cfg(unix)]
pub(crate) fn link_file(target: &Path, link: &Path) -> bool {
    std::os::unix::fs::symlink(target, link).unwrap();
    true
}

/// `target` needn't exist. False, after printing why, when Windows withholds the privilege and `CI` isn't set.
/// Any other failure panics.
#[cfg(windows)]
pub(crate) fn link_file(target: &Path, link: &Path) -> bool {
    const ERROR_PRIVILEGE_NOT_HELD: i32 = 1314;
    let message = "a file link needs Developer Mode or an elevated shell on Windows";
    match std::os::windows::fs::symlink_file(target, link) {
        Ok(()) => true,
        Err(error)
            if error.raw_os_error() == Some(ERROR_PRIVILEGE_NOT_HELD)
                && std::env::var_os("CI").is_none() =>
        {
            eprintln!("skipping the file link cases: {message}");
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
    reason = "the test reads the permissions to change them"
)]
pub(crate) fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions).unwrap();
}

/// Checks that write access is really gone.
pub(crate) fn make_read_only(path: &Path) {
    set_read_only(path, true);
    assert!(
        !can_open_for_writing(path),
        "the tests that take away write access can't run as root"
    );
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test checks that the file really can't be opened for writing"
)]
fn can_open_for_writing(path: &Path) -> bool {
    std::fs::File::options().write(true).open(path).is_ok()
}
