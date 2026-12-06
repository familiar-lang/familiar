use std::path::Path;
use std::process::Command;

use tempfile::TempDir;

/// What one run of `fam` gave.
pub struct Run {
    pub code: i32,
    pub stdout: String,
    pub stderr: String,
}

/// A temporary project folder holding each file, given as a path with `/` and its bytes.
pub fn project(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for (path, bytes) in files {
        let path = dir.path().join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

/// Runs `fam` with `args` in `dir`. Each stream must hold no CR and, when not empty, end in exactly one LF.
pub fn fam(dir: &Path, args: &[&str]) -> Run {
    let output = Command::new(env!("CARGO_BIN_EXE_fam"))
        .args(args)
        .current_dir(dir)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    for text in [&stdout, &stderr] {
        assert!(!text.contains('\r'), "a CR in {text:?}");
        assert!(
            text.is_empty() || (text.ends_with('\n') && !text.ends_with("\n\n")),
            "not one final LF in {text:?}"
        );
    }
    Run {
        code: output.status.code().unwrap(),
        stdout,
        stderr,
    }
}
