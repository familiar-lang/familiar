use std::path::Path;
use std::process::{Command, ExitStatus};

/// `FORMATTED` with its body indented two spaces.
pub(crate) const UNFORMATTED: &str =
    "// Says hello.\nfunction hello() -> String\n{\n  return \"Hello, world!\"\n}\n";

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

    /// What `--json` printed.
    pub(crate) fn report(&self) -> serde_json::Value {
        serde_json::from_str(&self.stdout).unwrap()
    }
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

pub(crate) fn fam_command(dir: &Path, args: &[&str]) -> Command {
    let mut command = Command::new(env!("CARGO_BIN_EXE_fam"));
    command.args(args).current_dir(dir);
    command
}

pub(crate) fn fam(dir: &Path, args: &[&str]) -> Run {
    let output = fam_command(dir, args).output().unwrap();
    Run::new(output.status, output.stdout, output.stderr)
}
