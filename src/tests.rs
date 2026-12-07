use tempfile::TempDir;

use crate::project::LANGUAGE_VERSION;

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
