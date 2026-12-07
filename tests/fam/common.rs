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
