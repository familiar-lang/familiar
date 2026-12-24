use std::path::Path;

use crate::common::{
    FILE_LIMIT, FORMATTED, UNFORMATTED, bytes, codes, fam, link_file, problems, project,
};

const BROKEN: &str =
    "// Says hello.\nfunction hello( -> String\n{\n    return \"Hello, world!\"\n}\n";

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

/// Checks that write access is really gone.
fn make_read_only(path: &Path) {
    set_read_only(path, true);
    assert!(
        !can_open_for_writing(path),
        "the tests that take away write access can't run as root"
    );
}

#[test]
fn fmt_writes_a_source_that_starts_with_a_byte_order_mark() {
    let dir = project(&[("a.fam", format!("\u{feff}{UNFORMATTED}").as_bytes())]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "wrote a.fam\n", "")
    );
    assert!(bytes(&dir.path().join("a.fam")).ends_with(FORMATTED.as_bytes()));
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
fn fmt_writes_a_source_with_a_problem_from_checking() {
    let twice = |text: &str| format!("{text}\n{text}");
    let returns = "function a() -> Text\n{}\n\nfunction b() -> Int\n{\n    return \"a\"\n}\n\nfunction c() -> Int\n{}\n";
    let call = "function d() -> Int\n{\n    return d(1)\n}\n";
    let dir = project(&[
        ("call.fam", call.replace("d(1)", "d ( 1 )").as_bytes()),
        ("hello.fam", twice(UNFORMATTED).as_bytes()),
        ("name.fam", b"function say_hello( )\n{}\n"),
        ("returns.fam", returns.replace("()", "( )").as_bytes()),
    ]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (
            0,
            "wrote call.fam\nwrote hello.fam\nwrote name.fam\nwrote returns.fam\n",
            ""
        )
    );
    assert_eq!(bytes(&dir.path().join("call.fam")), call.as_bytes());
    assert_eq!(
        bytes(&dir.path().join("hello.fam")),
        twice(FORMATTED).as_bytes()
    );
    assert_eq!(
        bytes(&dir.path().join("name.fam")),
        b"function say_hello()\n{}\n"
    );
    assert_eq!(bytes(&dir.path().join("returns.fam")), returns.as_bytes());
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(
        codes(&run.stdout),
        [
            "FAM0014", "FAM0008", "FAM0009", "FAM0011", "FAM0012", "FAM0013"
        ],
        "{}",
        run.stdout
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
fn fmt_leaves_a_file_with_any_problem_from_parsing() {
    let text = "function match ( )\n{}\n";
    let dir = project(&[("match.fam", text.as_bytes())]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    assert_eq!(codes(&run.stdout), ["FAM0010"], "{}", run.stdout);
    assert_eq!(bytes(&dir.path().join("match.fam")), text.as_bytes());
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
fn fmt_leaves_a_source_whose_formatted_text_is_too_large_and_exits_1() {
    let mut big = b"// ".to_vec();
    big.resize(FILE_LIMIT, b'x');
    let dir = project(&[("big.fam", &big), ("hello.fam", UNFORMATTED.as_bytes())]);
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    insta::assert_snapshot!("fmt_formatted_text_too_large", run.stdout);
    assert!(bytes(&dir.path().join("big.fam")) == big, "big.fam changed");
    assert_eq!(bytes(&dir.path().join("hello.fam")), FORMATTED.as_bytes());
    let again = fam(dir.path(), &["fmt"]);
    let alone = run.stdout.strip_prefix("wrote hello.fam\n\n");
    assert_eq!((again.code, again.stderr.as_str()), (1, ""));
    assert_eq!(Some(again.stdout.as_str()), alone);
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
    if !link_file(&target, &dir.path().join("linked.fam")) {
        return;
    }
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
            "fam: can't write `b.fam`. Check that you can write it, then run `fam` again.\n"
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

/// A source far past the limit `fmt_under_a_size_limit` sets, that isn't in the one format, since its lines end in CR LF.
#[cfg(unix)]
fn large() -> String {
    "// Says hello.\r\n".repeat(400)
}

/// The limit is one 1024-byte block, with the signal for passing it ignored, so a write past the limit fails and `fam` goes on.
/// It gives how the run ended and its stderr, and checks that stdout is empty, since the one write fails.
#[cfg(unix)]
fn fmt_under_a_size_limit(dir: &Path) -> (std::process::ExitStatus, String) {
    let script = r#"trap "" XFSZ; ulimit -f 1; exec "$0" fmt"#;
    let output = std::process::Command::new("bash")
        .args(["-c", script, env!("CARGO_BIN_EXE_fam")])
        // A build for coverage can't write its profile past the limit either, and says so on stderr.
        .env("LLVM_PROFILE_FILE", "/dev/null")
        .current_dir(dir)
        .output()
        .unwrap();
    assert_eq!(String::from_utf8(output.stdout).unwrap(), "", "stdout");
    (output.status, String::from_utf8(output.stderr).unwrap())
}

/// Putting the old text back stops at the same limit after it has written over all that the new text did, which holds only because the length is set after the text.
#[cfg(unix)]
#[test]
fn a_write_stopped_partway_says_the_source_may_be_part_written() {
    let old = large();
    let dir = project(&[("x.fam", old.as_bytes())]);
    let (status, stderr) = fmt_under_a_size_limit(dir.path());
    assert_eq!(
        (status.code(), stderr.as_str()),
        (
            Some(2),
            "fam: `x.fam` wasn't written whole and may hold part of the new text. Put its old text back, such as from version control, then run `fam` again.\n"
        )
    );
    assert!(
        bytes(&dir.path().join("x.fam")) == old.as_bytes(),
        "x.fam doesn't hold its old text"
    );
}

/// A source just under the size limit whose format is just over it, so its old text goes back whole.
#[cfg(unix)]
#[test]
fn a_short_source_fmt_grows_past_the_limit_keeps_its_old_text() {
    let source = |text: &str| {
        let functions: Vec<_> = "abcdefghijklm"
            .chars()
            .map(|name| text.replace("function hello", &format!("function hello{name}")))
            .collect();
        format!("// {}\n\n{}", "x".repeat(67), functions.join("\n"))
    };
    let (old, new) = (source(UNFORMATTED), source(FORMATTED));
    assert_eq!(
        (old.len(), new.len()),
        (1020, 1046),
        "the lengths around the limit"
    );
    let dir = project(&[("x.fam", old.as_bytes())]);
    let (status, stderr) = fmt_under_a_size_limit(dir.path());
    assert_eq!(
        (status.code(), stderr.as_str()),
        (
            Some(2),
            "fam: `x.fam` couldn't be written, so its old text was put back. Check that no other program has it open, then run `fam` again.\n"
        )
    );
    assert_eq!(bytes(&dir.path().join("x.fam")), old.as_bytes());
}

#[test]
fn fmt_formats_a_project_end_to_end() {
    let hello = "// Says hello.\r\nfunction hello() -> String {\r\n  return \"Hello, world\"\r\n}";
    let dir = project(&[("hello.fam", hello.as_bytes())]);
    let root = dir.path();

    let run = fam(root, &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let report: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(problems(&report), [("FAM0006", "hello.fam", Some(1))]);
    assert_eq!(report["problems"][0]["formatted"], "// Says hello.");

    let broken = "// Greets.\r\nfunction greet( -> String\r\n{\r\n    return \"Hi\"\r\n}\r\n";
    std::fs::write(root.join("broken.fam"), broken).unwrap();
    let run = fam(root, &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (
            1,
            "wrote hello.fam\n\nFAM0005  syntax problem                        broken.fam:2\n         Expected a parameter's name or `)`, found `->`.\n\n1 problem\n",
            ""
        )
    );
    assert_eq!(bytes(&root.join("broken.fam")), broken.as_bytes());
    assert_eq!(
        bytes(&root.join("hello.fam")),
        b"// Says hello.\nfunction hello() -> String\n{\n    return \"Hello, world\"\n}\n"
    );

    let run = fam(root, &["check", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (1, ""));
    let report: serde_json::Value = serde_json::from_str(&run.stdout).unwrap();
    assert_eq!(problems(&report), [("FAM0005", "broken.fam", Some(2))]);

    // The mended source keeps its CR LF, so `fmt` has it to write.
    std::fs::write(root.join("broken.fam"), broken.replace("greet(", "greet()")).unwrap();
    let run = fam(root, &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "wrote broken.fam\n", "")
    );
    let run = fam(root, &["check"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "no problems\n", "")
    );
    let run = fam(root, &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (0, "nothing to write\n", "")
    );

    let outside = tempfile::tempdir().unwrap();
    let target = outside.path().join("shared.fam");
    std::fs::write(&target, UNFORMATTED).unwrap();
    if !link_file(&target, &root.join("shared.fam")) {
        return;
    }
    let run = fam(root, &["fmt"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (
            1,
            "FAM0003  link                                  shared.fam\n         `fam` never follows a link. Put the file or folder itself here.\n\n1 problem\n",
            ""
        )
    );
    assert_eq!(bytes(&target), UNFORMATTED.as_bytes());
}
