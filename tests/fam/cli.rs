use crate::common::{bytes, fam, project};

#[test]
fn check_in_a_project_folder_prints_no_problems_and_exits_0() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    insta::assert_snapshot!("check_clean", run.stdout);
}

#[test]
fn check_in_a_subfolder_finds_the_project_above() {
    let dir = project(&[("sub/notes.txt", b"notes\n")]);
    let run = fam(&dir.path().join("sub"), &["check"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    assert!(run.stdout.contains("no problems"));
}

#[test]
fn check_outside_a_project_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["check"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("check_outside_a_project", run.stderr);
}

#[cfg(unix)]
#[test]
fn check_in_a_deleted_folder_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    let gone = dir.path().join("gone");
    std::fs::create_dir(&gone).unwrap();
    let output = std::process::Command::new("sh")
        .args([
            "-c",
            r#"rmdir "$PWD" && exec "$0" check"#,
            env!("CARGO_BIN_EXE_fam"),
        ])
        .current_dir(&gone)
        .output()
        .unwrap();
    let stdout = String::from_utf8(output.stdout).unwrap();
    let stderr = String::from_utf8(output.stderr).unwrap();
    assert_eq!((output.status.code(), stdout.as_str()), (Some(2), ""));
    assert_eq!(
        stderr,
        "fam: can't read the current folder. Check that it still exists, then run `fam` again.\n"
    );
}

#[test]
fn unknown_command_exits_2_and_names_the_nearest() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["chekc"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("unknown_command", run.stderr);
}

#[test]
fn an_unknown_command_far_from_every_command_lists_them() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["frobnicate"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("unknown_command_far", run.stderr);
}

#[test]
fn no_command_exits_2_and_names_the_commands() {
    let dir = project(&[]);
    let run = fam(dir.path(), &[]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("no_command", run.stderr);
}

#[test]
fn an_unknown_option_exits_2_and_names_the_nearest() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["check", "--jsno"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("check_unknown_option", run.stderr);
}

#[test]
fn an_unknown_option_far_from_every_option_lists_them() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["check", "--version"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("check_unknown_option_far", run.stderr);
}

#[test]
fn a_short_option_lists_the_options_and_a_word_with_a_value_still_names_json() {
    let dir = project(&[]);
    for option in ["-json", "-j", "-", "--"] {
        let run = fam(dir.path(), &["check", option]);
        assert_eq!((run.code, run.stdout.as_str()), (2, ""));
        assert!(
            run.stderr.contains(&format!("unknown option `{option}`")),
            "{option}: {}",
            run.stderr
        );
        assert!(
            run.stderr.ends_with("with an option: `--json`.\n"),
            "{option}: {}",
            run.stderr
        );
    }
    let run = fam(dir.path(), &["check", "--json=x"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(
        run.stderr.contains("Did you mean `--json`?"),
        "{}",
        run.stderr
    );
}

#[test]
fn json_given_twice_is_the_same_as_once() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["check", "--json", "--json"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    assert_eq!(
        run.stdout,
        "{\"formatVersion\":1,\"positionEncoding\":\"utf-8\",\"problems\":[]}\n"
    );
}

#[test]
fn a_tool_error_with_json_is_text_on_stderr() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["check", "--json"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(
        run.stderr.starts_with("fam: no `fam.project`"),
        "{}",
        run.stderr
    );
}

#[test]
fn check_takes_no_arguments() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["check", "extra"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("check_takes_no_arguments", run.stderr);
}

#[test]
fn fam_help_says_fam_takes_no_options() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["--help"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("fam_takes_no_options", run.stderr);
}

#[test]
fn fam_takes_no_options_yet() {
    let dir = project(&[]);
    for option in ["-h", "--version"] {
        let run = fam(dir.path(), &[option]);
        assert_eq!((run.code, run.stdout.as_str()), (2, ""));
        assert!(run.stderr.contains("`fam` takes no options"));
        assert!(run.stderr.contains(&format!("`{option}`")));
        assert!(run.stderr.contains("`check`"));
    }
}

#[test]
fn the_first_wrong_argument_is_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["chekc", "--json"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(run.stderr.contains("unknown command `chekc`"));
    let run = fam(dir.path(), &["check", "extra", "--json"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(run.stderr.contains("`check` takes no arguments"));
}

#[test]
fn the_first_wrong_argument_after_an_option_is_the_error() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["check", "--json", "extra", "--jsno"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(
        run.stderr
            .contains("`check` takes no arguments, but got `extra`"),
        "{}",
        run.stderr
    );
    let run = fam(dir.path(), &["check", "--json", "--jsno", "extra"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert!(
        run.stderr.contains("unknown option `--jsno`"),
        "{}",
        run.stderr
    );
}

#[test]
fn fmt_takes_no_options_and_no_arguments() {
    let text = b"// Says hello.  \n";
    let dir = project(&[("hello.fam", text)]);
    let hello = dir.path().join("hello.fam");

    let run = fam(dir.path(), &["fmt", "--check"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("fmt_takes_no_options", run.stderr);
    let run = fam(dir.path(), &["fmt", "hello.fam"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("fmt_takes_no_arguments", run.stderr);
    for (args, message) in [
        (
            ["fmt", "-", "hello.fam"],
            "fam: `fmt` takes no options, but got `-`. Run `fam fmt` alone, or `fam check` to see which files it would change.\n",
        ),
        (
            ["fmt", ".", "--check"],
            "fam: `fmt` takes no arguments, but got `.`. Run `fam fmt` alone, or `fam check` to see which files it would change.\n",
        ),
    ] {
        let run = fam(dir.path(), &args);
        assert_eq!(
            (run.code, run.stdout.as_str(), run.stderr.as_str()),
            (2, "", message)
        );
    }
    assert_eq!(bytes(&hello), text);

    let outside = tempfile::tempdir().unwrap();
    let run = fam(outside.path(), &["fmt", "--check"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (
            2,
            "",
            "fam: `fmt` takes no options, but got `--check`. Run `fam fmt` alone, or `fam check` to see which files it would change.\n"
        )
    );
}

#[test]
fn fmt_outside_a_project_names_fam_fmt() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["fmt"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("fmt_outside_a_project", run.stderr);
}
