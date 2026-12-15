use std::path::Path;

use crate::common::{FILE_LIMIT, FORMATTED, UNFORMATTED, bytes, codes, fam, link_file, project};

/// A source with a syntax problem on line 2.
const BROKEN: &str =
    "// Says hello.\nfunction hello( -> String\n{\n    return \"Hello, world!\"\n}\n";

/// The names in the folder `dir`, sorted.
#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "the test checks what `fam` left in the folder"
)]
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = std::fs::read_dir(dir)
        .unwrap()
        .map(|entry| entry.unwrap().file_name().into_string().unwrap())
        .collect();
    names.sort();
    names
}

#[cfg(unix)]
#[expect(clippy::disallowed_methods, reason = "the test reads the mode")]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test reads the permissions to change them"
)]
fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test checks that the file really can't be opened for writing"
)]
fn can_open_for_writing(path: &Path) -> bool {
    std::fs::File::options().write(true).open(path).is_ok()
}

/// Takes away write access to `path`, and checks that it is really gone.
fn make_read_only(path: &Path) {
    set_read_only(path, true);
    assert!(
        !can_open_for_writing(path),
        "the tests that take away write access can't run as root"
    );
}

#[test]
fn fmt_writes_every_source_and_names_each() {
    let dir = project(&[
        ("b.fam", UNFORMATTED.as_bytes()),
        ("a/x.fam", UNFORMATTED.as_bytes()),
        ("a-b.fam", UNFORMATTED.as_bytes()),
        ("c.fam", FORMATTED.as_bytes()),
    ]);
    let c = dir.path().join("c.fam");
    make_read_only(&c);
    let run = fam(&dir.path().join("a"), &["fmt"]);
    set_read_only(&c, false);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    insta::assert_snapshot!("fmt_wrote", run.stdout);
    for path in ["a-b.fam", "a/x.fam", "b.fam", "c.fam"] {
        assert_eq!(
            bytes(&dir.path().join(path)),
            FORMATTED.as_bytes(),
            "{path}"
        );
    }
}

#[test]
fn fmt_on_a_formatted_project_writes_nothing() {
    let dir = project(&[("hello.fam", FORMATTED.as_bytes())]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "nothing to write\n", "")
    );
}

#[test]
fn fmt_leaves_a_file_with_a_syntax_problem_and_exits_1() {
    let a = "// Greets.\r\nfunction greet( -> String\r\n";
    let b = "say hello\r\n";
    let c = FORMATTED.replace('\n', "\r\n");
    let dir = project(&[
        ("a.fam", a.as_bytes()),
        ("b.fam", b.as_bytes()),
        ("c.fam", c.as_bytes()),
    ]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("fmt_left_a_file", run.stdout);
    assert_eq!(bytes(&dir.path().join("a.fam")), a.as_bytes());
    assert_eq!(bytes(&dir.path().join("b.fam")), b.as_bytes());
    assert_eq!(bytes(&dir.path().join("c.fam")), FORMATTED.as_bytes());
}

#[test]
fn fmt_leaves_a_file_too_large_and_exits_1() {
    let big = vec![b'\n'; FILE_LIMIT + 1];
    let dir = project(&[("big.fam", &big), ("hello.fam", UNFORMATTED.as_bytes())]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert!(bytes(&dir.path().join("big.fam")) == big, "big.fam changed");
    assert_eq!(bytes(&dir.path().join("hello.fam")), FORMATTED.as_bytes());
    let check = fam(dir.path(), &["check"]);
    assert_eq!(codes(&check.stdout), ["FAM0007"], "{}", check.stdout);
    assert_eq!(run.stdout, format!("wrote hello.fam\n\n{}", check.stdout));
}

#[test]
fn fmt_with_nothing_written_prints_the_problems_alone() {
    let dir = project(&[("hello.fam", BROKEN.as_bytes())]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert!(run.stdout.starts_with("FAM0005"), "{}", run.stdout);
}

#[test]
fn fmt_prints_the_problems_check_prints_for_files_it_cant_read() {
    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("target.fam");
    std::fs::write(&target, UNFORMATTED).unwrap();
    let dir = project(&[
        ("fam.project", b"language\n"),
        ("bad.fam", b"\xff"),
        ("good.fam", UNFORMATTED.as_bytes()),
    ]);
    link_file(&target, &dir.path().join("linked.fam"));
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(
        codes(&run.stdout),
        ["FAM0001", "FAM0002", "FAM0003"],
        "{}",
        run.stdout
    );
    assert!(
        run.stdout.starts_with("wrote good.fam\n\n"),
        "{}",
        run.stdout
    );
    assert_eq!(bytes(&dir.path().join("good.fam")), FORMATTED.as_bytes());
    assert_eq!(bytes(&target), UNFORMATTED.as_bytes());
    assert_eq!(bytes(&dir.path().join("bad.fam")), b"\xff");
    assert_eq!(bytes(&dir.path().join("fam.project")), b"language\n");
}

#[test]
fn a_write_that_fails_stops_fmt_and_names_the_files_before_it() {
    let dir = project(&[
        ("a/broken.fam", BROKEN.as_bytes()),
        ("a/x.fam", UNFORMATTED.as_bytes()),
        ("b.fam", UNFORMATTED.as_bytes()),
        ("c.fam", UNFORMATTED.as_bytes()),
    ]);
    let b = dir.path().join("b.fam");
    make_read_only(&b);
    let run = fam(dir.path(), &["fmt"]);
    set_read_only(&b, false);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (
            2,
            "wrote a/x.fam\n",
            "fam: can't write `b.fam`. Check that you can write it and its folder, then run `fam` again.\n"
        )
    );
    assert_eq!(bytes(&dir.path().join("a/x.fam")), FORMATTED.as_bytes());
    assert_eq!(bytes(&dir.path().join("c.fam")), UNFORMATTED.as_bytes());
}

#[test]
fn fmt_escapes_control_characters_in_a_path() {
    let dir = project(&[("a\u{7f}.fam", UNFORMATTED.as_bytes())]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "wrote a\\u{7f}.fam\n", "")
    );
}

/// Linux's number for SIGXFSZ, the signal that ends a process when it writes past its file size limit.
#[cfg(unix)]
const SIGXFSZ: i32 = 25;

/// A source of over 5 KB, far past the size limit, that isn't in the one format, since its lines end in CR LF.
#[cfg(unix)]
fn large() -> String {
    "// Says hello.\r\n".repeat(400)
}

/// Runs `fam fmt` in `dir` with a file size limit of one 1024-byte block, so the write passes the limit.
/// With `ignore_the_signal` the signal is ignored and the write fails, so `fam` goes on; without it the signal ends the run.
/// It gives how the run ended and its stderr, and checks that stdout is empty, since the one write fails or is cut off.
/// A run that a signal ends has no exit code, so the runner in `common` can't report it.
#[cfg(unix)]
fn fmt_under_a_size_limit(
    dir: &Path,
    ignore_the_signal: bool,
) -> (std::process::ExitStatus, String) {
    let trap = if ignore_the_signal {
        r#"trap "" XFSZ; "#
    } else {
        ""
    };
    let script = format!(r#"{trap}ulimit -c 0; ulimit -f 1; exec "$0" fmt"#);
    let mut command = std::process::Command::new("bash");
    command.args(["-c", &script, env!("CARGO_BIN_EXE_fam")]);
    if ignore_the_signal {
        // A build for coverage can't write its profile past the limit either, and says so on stderr. A killed run writes none.
        command.env("LLVM_PROFILE_FILE", "/dev/null");
    }
    let output = command.current_dir(dir).output().unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "", "stdout");
    (output.status, String::from_utf8(output.stderr).unwrap())
}

#[cfg(unix)]
#[test]
fn a_killed_fmt_leaves_the_old_file_whole() {
    use std::os::unix::fs::PermissionsExt;
    use std::os::unix::process::ExitStatusExt;

    let old = large();
    let new = old.replace('\r', "");
    let dir = project(&[("x.fam", old.as_bytes())]);
    let file = dir.path().join("x.fam");
    std::fs::set_permissions(&file, std::fs::Permissions::from_mode(0o640)).unwrap();
    let (status, stderr) = fmt_under_a_size_limit(dir.path(), false);
    // A system that hands cores to a program reports one whatever `ulimit -c` says, so only the signal is asserted.
    assert_eq!(status.signal(), Some(SIGXFSZ), "{status:?}");
    assert_eq!(stderr, "", "stderr");
    assert_eq!(bytes(&file), old.as_bytes());
    let left: Vec<_> = names(dir.path())
        .into_iter()
        .filter(|name| name != "fam.project" && name != "x.fam")
        .collect();
    let [leftover] = left.as_slice() else {
        panic!("not one new file: {left:?}");
    };
    let leftover = dir.path().join(leftover);
    let text = bytes(&leftover);
    assert!(
        !text.is_empty() && new.as_bytes().starts_with(&text),
        "{text:?}"
    );
    assert_eq!(mode(&leftover), 0o640);

    let run = fam(dir.path(), &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "wrote x.fam\n", "")
    );
    assert_eq!(bytes(&file), new.as_bytes());
}

#[cfg(unix)]
#[test]
fn a_failed_write_leaves_no_temporary_file() {
    let old = large();
    let dir = project(&[("x.fam", old.as_bytes())]);
    let (status, stderr) = fmt_under_a_size_limit(dir.path(), true);
    assert_eq!(
        (status.code(), stderr.as_str()),
        (
            Some(2),
            "fam: can't write `x.fam`. Check that you can write it and its folder, then run `fam` again.\n"
        )
    );
    assert_eq!(names(dir.path()), ["fam.project", "x.fam"]);
    assert_eq!(bytes(&dir.path().join("x.fam")), old.as_bytes());
}
