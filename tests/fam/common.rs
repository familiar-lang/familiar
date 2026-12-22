use std::path::Path;
use std::process::{Command, ExitStatus};

use tempfile::TempDir;

pub(crate) const FORMATTED: &str =
    "// Says hello.\nfunction hello() -> String\n{\n    return \"Hello, world!\"\n}\n";

/// `FORMATTED` with its body indented two spaces.
pub(crate) const UNFORMATTED: &str =
    "// Says hello.\nfunction hello() -> String\n{\n  return \"Hello, world!\"\n}\n";

/// Written apart from `FILE_LIMIT_MIB` in `src/project.rs`, so a changed limit turns the tests red.
pub(crate) const FILE_LIMIT: usize = 4_194_304;

pub(crate) struct Run {
    pub(crate) code: i32,
    pub(crate) stdout: String,
    pub(crate) stderr: String,
}

impl Run {
    /// Snapshots drop what this checks: each stream holds no CR, and when not empty, it starts with no blank line and ends in one LF with no whitespace before it.
    pub(crate) fn new(status: ExitStatus, stdout: Vec<u8>, stderr: Vec<u8>) -> Self {
        let stdout = String::from_utf8(stdout).unwrap();
        let stderr = String::from_utf8(stderr).unwrap();
        for text in [&stdout, &stderr] {
            assert!(!text.contains('\r'), "a CR in {text:?}");
            assert!(!text.starts_with('\n'), "a leading blank line in {text:?}");
            assert!(
                text.is_empty() || *text == format!("{}\n", text.trim_end()),
                "not one final LF after the last non-whitespace in {text:?}"
            );
        }
        Run {
            code: status.code().unwrap(),
            stdout,
            stderr,
        }
    }
}

/// `FAM` and four digits.
pub(crate) fn is_code(word: &str) -> bool {
    word.strip_prefix("FAM")
        .is_some_and(|number| number.len() == 4 && number.bytes().all(|b| b.is_ascii_digit()))
}

/// In the order the report printed them.
pub(crate) fn codes(stdout: &str) -> Vec<&str> {
    stdout
        .lines()
        .filter(|line| line.starts_with("FAM"))
        .filter_map(|line| line.split_whitespace().next())
        .collect()
}

/// Each problem's code, path and line in a `--json` report, in the report's order.
pub(crate) fn problems(report: &serde_json::Value) -> Vec<(&str, &str, Option<u64>)> {
    report["problems"]
        .as_array()
        .unwrap()
        .iter()
        .map(|problem| {
            let location = &problem["location"];
            (
                problem["code"].as_str().unwrap(),
                location["path"].as_str().unwrap(),
                location.get("line").map(|line| line.as_u64().unwrap()),
            )
        })
        .collect()
}

/// A new folder, filled as `fill` says.
pub(crate) fn project(files: &[(&str, &[u8])]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    fill(dir.path(), files);
    dir
}

/// `fam.project` for the current language version, then each file, given as a path with `/` and its bytes.
/// A file named `fam.project` replaces the first.
pub(crate) fn fill(dir: &Path, files: &[(&str, &[u8])]) {
    let first: (&str, &[u8]) = ("fam.project", b"language 0.1\n");
    for (path, bytes) in std::iter::once(&first).chain(files) {
        let path = dir.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
}

pub(crate) fn fam_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fam"));
    command.args(args).current_dir(dir);
    command
}

pub(crate) fn fam(dir: &Path, args: &[&str]) -> Run {
    let output = fam_command(dir, args).output().unwrap();
    Run::new(output.status, output.stdout, output.stderr)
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
    let output = Command::new("cmd")
        .args(["/C", "mklink", "/J"])
        .arg(link)
        .arg(target)
        .output()
        .unwrap();
    assert!(output.status.success(), "mklink /J failed: {output:?}");
}
