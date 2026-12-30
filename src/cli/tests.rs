use std::ffi::OsString;
use std::io::{self, Write};
use std::path::Path;

use super::{nearest, run};
use crate::tests::files::{bytes, project};

/// A source with a test that passes.
const PASSES: &[u8] = b"test     \"passes\" {\n    expect true\n}\n";

/// `run`'s exit code, stdout and stderr.
fn call(args: &[OsString], cwd: &Path) -> (u8, String, String) {
    let (mut out, mut err) = (Vec::new(), Vec::new());
    let code = run(args, cwd, &mut out, &mut err);
    (
        code,
        String::from_utf8(out).unwrap(),
        String::from_utf8(err).unwrap(),
    )
}

struct Closed;

impl Write for Closed {
    fn write(&mut self, _: &[u8]) -> io::Result<usize> {
        Err(io::Error::other("closed"))
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("closed"))
    }
}

/// Takes every write and fails every flush.
struct Unflushed;

impl Write for Unflushed {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Err(io::Error::other("closed"))
    }
}

/// Keeps the text of each flush apart, and fails the flush that makes it `fails_at` texts.
struct Flushes {
    texts: Vec<String>,
    unflushed: Vec<u8>,
    fails_at: usize,
}

impl Write for Flushes {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.unflushed.write(buf)
    }

    fn flush(&mut self) -> io::Result<()> {
        let text = std::mem::take(&mut self.unflushed);
        self.texts.push(String::from_utf8(text).unwrap());
        if self.texts.len() == self.fails_at {
            return Err(io::Error::other("closed"));
        }
        Ok(())
    }
}

#[cfg(unix)]
fn not_unicode() -> OsString {
    use std::os::unix::ffi::OsStringExt;
    OsString::from_vec(vec![0xff])
}

#[cfg(windows)]
fn not_unicode() -> OsString {
    use std::os::windows::ffi::OsStringExt;
    OsString::from_wide(&[0xD800])
}

#[test]
fn nearest_names_the_closest_candidate_and_the_first_on_a_tie() {
    assert_eq!(nearest("tset", &["check", "fmt", "test"]), Some("test"));
    assert_eq!(nearest("chekc", &["check"]), Some("check"));
    assert_eq!(nearest("fmtcheck", &["fmt", "check"]), Some("check"));
    assert_eq!(nearest("abcd", &["xbcd", "abcx"]), Some("xbcd"));
}

#[test]
fn nearest_names_a_spelling_only_over_the_cutoff() {
    assert_eq!(nearest("chek", &["check", "fmt"]), Some("check"));
    assert_eq!(nearest("c", &["check", "fmt"]), Some("check"));
    assert_eq!(nearest("fmod", &["check", "fmt"]), Some("fmt"));
    for word in ["help", "run", "doc", "lint", "format", "test", "chk"] {
        assert_eq!(nearest(word, &["check", "fmt"]), None, "{word}");
    }
}

#[test]
fn nearest_compares_an_option_after_its_dashes() {
    assert_eq!(nearest("--jo", &["--json"]), Some("--json"));
    for word in ["--version", "-json", "-j", "-", "--"] {
        assert_eq!(nearest(word, &["--json"]), None, "{word}");
    }
}

#[test]
fn a_command_or_option_in_another_case_is_unknown() {
    let dir = project(&[]);
    for (args, message) in [
        (vec!["CHECK"], "unknown command `CHECK`"),
        (vec!["FMT"], "unknown command `FMT`"),
        (vec!["check", "--JSON"], "unknown option `--JSON`"),
    ] {
        let args: Vec<_> = args.into_iter().map(OsString::from).collect();
        let (code, out, err) = call(&args, dir.path());
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains(message), "{err}");
    }
}

#[test]
fn a_failed_write_exits_2() {
    let stops_the_tests = b"say\n";
    for (command, source) in [
        ("check", PASSES),
        ("test", PASSES),
        ("test", stops_the_tests),
    ] {
        let dir = project(&[("a.fam", source)]);
        let args = [OsString::from(command)];
        let mut err = Vec::new();
        assert_eq!(run(&args, dir.path(), &mut Closed, &mut err), 2);
        assert_eq!(
            String::from_utf8(err).unwrap(),
            "fam: can't write to stdout. Check that it is open, then run `fam` again.\n"
        );
        assert_eq!(run(&args, dir.path(), &mut Closed, &mut Closed), 2);
    }
}

#[test]
fn help_and_version_exit_2_when_the_write_fails() {
    let dir = project(&[]);
    for args in [
        &["--help"][..],
        &["--version"],
        &["check", "--help"],
        &["fmt", "--help"],
        &["test", "--help"],
    ] {
        let args: Vec<OsString> = args.iter().map(OsString::from).collect();
        let mut err = Vec::new();
        assert_eq!(
            (
                run(&args, dir.path(), &mut Closed, &mut err),
                String::from_utf8(err).unwrap().as_str()
            ),
            (
                2,
                "fam: can't write to stdout. Check that it is open, then run `fam` again.\n"
            ),
            "{args:?}"
        );
    }
}

#[test]
fn a_failed_flush_exits_2() {
    let dir = project(&[("a.fam", PASSES)]);
    for command in ["check", "test"] {
        let args = [OsString::from(command)];
        let mut err = Vec::new();
        let code = run(&args, dir.path(), &mut Unflushed, &mut err);
        assert_eq!(code, 2);
        assert!(err.starts_with(b"fam: can't write to stdout"), "{command}");
    }
}

#[test]
fn each_test_prints_as_it_ends_and_a_failed_write_ends_the_run() {
    let fails = b"test \"fails\" {\n    expect false\n}\n";
    let dir = project(&[("a.fam", fails), ("b.fam", PASSES)]);
    let (_, report, _) = call(&[OsString::from("check")], dir.path());
    let texts = [
        &format!("{report}\n"),
        "fail  a.fam:1  fails\n      a.fam:2  The condition is `false`.\n",
        "pass  b.fam:1  passes\n",
        "\n2 tests: 1 passed, 1 failed\ncaller refusals: 0 of 0 covered, 0 on routes and 0 in caller functions\nchecks of the caller: 0 of 0 make a difference\n",
    ];
    for fails_at in 1..=texts.len() {
        let mut out = Flushes {
            texts: Vec::new(),
            unflushed: Vec::new(),
            fails_at,
        };
        let mut err = Vec::new();
        let code = run(&[OsString::from("test")], dir.path(), &mut out, &mut err);
        assert_eq!(out.texts, texts[..fails_at]);
        assert_eq!(code, 2);
        assert!(err.starts_with(b"fam: can't write to stdout"));
    }
}

#[test]
fn an_argument_that_isnt_unicode_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        vec![not_unicode()],
        vec![OsString::from("check"), not_unicode()],
        vec![OsString::from("fmt"), not_unicode()],
    ] {
        let (code, out, err) = call(&args, dir.path());
        assert_eq!((code, out.as_str()), (2, ""));
        assert_eq!(
            err,
            "fam: an argument isn't valid Unicode. Pass each argument as Unicode text.\n"
        );
    }
    let args = [
        OsString::from("check"),
        OsString::from("--json"),
        not_unicode(),
    ];
    let (code, _, err) = call(&args, dir.path());
    assert_eq!(code, 2);
    assert!(err.contains("isn't valid Unicode"));
}

#[test]
fn help_and_version_never_read_a_later_argument_that_isnt_unicode() {
    let dir = tempfile::tempdir().unwrap();
    for words in [
        vec!["--help"],
        vec!["--version"],
        vec!["check", "--help"],
        vec!["fmt", "--help"],
    ] {
        let mut args: Vec<OsString> = words.iter().map(OsString::from).collect();
        args.push(not_unicode());
        let (code, out, err) = call(&args, dir.path());
        assert_eq!((code, err.as_str()), (0, ""), "{words:?}");
        assert!(!out.is_empty(), "{words:?}");
    }
}

#[test]
fn a_wrong_argument_before_one_that_isnt_unicode_is_the_error() {
    let dir = project(&[]);
    for (wrong, message) in [
        ("--jsno", "unknown option `--jsno`"),
        ("extra", "`check` takes no arguments"),
    ] {
        let args = [
            OsString::from("check"),
            OsString::from(wrong),
            not_unicode(),
        ];
        let (code, out, err) = call(&args, dir.path());
        assert_eq!((code, out.as_str()), (2, ""));
        assert!(err.contains(message), "{err}");
    }
}

#[test]
fn a_tool_error_escapes_control_characters() {
    let dir = project(&[]);
    let (code, _, err) = call(&[OsString::from("a\u{1b}b")], dir.path());
    assert_eq!(code, 2);
    assert!(err.contains(r"a\u{1b}b"));
    assert!(!err.contains('\u{1b}'));
}

#[test]
fn fmt_stops_when_a_wrote_line_cant_be_printed() {
    let text = b"// Says hello.  \n";
    for closed in [true, false] {
        let dir = project(&[("a.fam", text), ("b.fam", text)]);
        let args = [OsString::from("fmt")];
        let mut err = Vec::new();
        let code = if closed {
            run(&args, dir.path(), &mut Closed, &mut err)
        } else {
            run(&args, dir.path(), &mut Unflushed, &mut err)
        };
        assert_eq!(
            (code, String::from_utf8(err).unwrap().as_str()),
            (
                2,
                "fam: can't write to stdout. Check that it is open, then run `fam` again.\n"
            ),
            "closed: {closed}"
        );
        assert_eq!(bytes(&dir.path().join("a.fam")), b"// Says hello.\n");
        assert_eq!(bytes(&dir.path().join("b.fam")), text);
    }
}
