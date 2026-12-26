use crate::common::fam;
use crate::files::{bytes, project};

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
    let run = crate::common::Run::new(output.status, output.stdout, output.stderr);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert_eq!(
        run.stderr,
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
fn a_short_option_lists_the_options() {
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
            run.stderr
                .ends_with("with an option: `--json`, `--help`.\n"),
            "{option}: {}",
            run.stderr
        );
    }
}

#[test]
fn an_unknown_option_with_a_value_is_named_by_its_name_alone() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["check", "--jsno=reports/2026/september.csv"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    assert_eq!(
        run.stderr,
        "fam: unknown option `--jsno` for `check`. Did you mean `--json`?\n"
    );
    let bare = fam(dir.path(), &["check", "--jsno"]);
    let secret = fam(dir.path(), &["check", "--jsno=secret"]);
    assert_eq!((secret.code, secret.stdout.as_str()), (2, ""));
    assert_eq!(secret.stderr, bare.stderr);
    for (args, message) in [
        (
            vec!["check", "--x=json"],
            "fam: unknown option `--x` for `check`. Run `fam check` alone or with an option: `--json`, `--help`.\n",
        ),
        (
            vec!["check", "-j=secret"],
            "fam: unknown option `-j` for `check`. Run `fam check` alone or with an option: `--json`, `--help`.\n",
        ),
        (
            vec!["check", "--=secret"],
            "fam: unknown option `--` for `check`. Run `fam check` alone or with an option: `--json`, `--help`.\n",
        ),
        (
            vec!["-x=secret"],
            "fam: unknown option `-x`. Run `fam` with a command, or with an option: `--help`, `--version`.\n",
        ),
        (
            vec!["--versoin=secret"],
            "fam: unknown option `--versoin`. Did you mean `--version`?\n",
        ),
        (
            vec!["fmt", "--hlep=secret"],
            "fam: unknown option `--hlep` for `fmt`. Did you mean `--help`?\n",
        ),
    ] {
        let run = fam(dir.path(), &args);
        assert_eq!(
            (run.code, run.stdout.as_str(), run.stderr.as_str()),
            (2, "", message),
            "{args:?}"
        );
    }
}

#[test]
fn an_option_that_takes_no_value_given_one_is_a_tool_error() {
    let dir = project(&[]);
    let run = fam(dir.path(), &["check", "--json=x"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("check_option_takes_no_value", run.stderr);
    for (args, message) in [
        (
            vec!["check", "--json="],
            "fam: option `--json` for `check` takes no value. Pass it with no `=`.\n",
        ),
        (
            vec!["check", "--json=a=b"],
            "fam: option `--json` for `check` takes no value. Pass it with no `=`.\n",
        ),
        (
            vec!["check", "--help=x"],
            "fam: option `--help` for `check` takes no value. Pass it with no `=`.\n",
        ),
        (
            vec!["check", "-h=x"],
            "fam: option `-h` for `check` takes no value. Pass it with no `=`.\n",
        ),
        (
            vec!["fmt", "--help=x"],
            "fam: option `--help` for `fmt` takes no value. Pass it with no `=`.\n",
        ),
        (
            vec!["--help=x"],
            "fam: option `--help` takes no value. Pass it with no `=`.\n",
        ),
        (
            vec!["--version=x"],
            "fam: option `--version` takes no value. Pass it with no `=`.\n",
        ),
    ] {
        let run = fam(dir.path(), &args);
        assert_eq!(
            (run.code, run.stdout.as_str(), run.stderr.as_str()),
            (2, "", message),
            "{args:?}"
        );
    }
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
fn fam_help_prints_the_commands_outside_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["--help"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    insta::assert_snapshot!("fam_help", run.stdout);
    let short = fam(dir.path(), &["-h"]);
    assert_eq!((short.code, short.stderr.as_str()), (0, ""));
    assert_eq!(short.stdout, run.stdout);
}

#[test]
fn a_command_help_prints_its_options_outside_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["check", "--help"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    insta::assert_snapshot!("check_help", run.stdout);
    let short = fam(dir.path(), &["check", "-h"]);
    assert_eq!((short.code, short.stderr.as_str()), (0, ""));
    assert_eq!(short.stdout, run.stdout);

    let run = fam(dir.path(), &["fmt", "--help"]);
    assert_eq!((run.code, run.stderr.as_str()), (0, ""));
    insta::assert_snapshot!("fmt_help", run.stdout);
    let short = fam(dir.path(), &["fmt", "-h"]);
    assert_eq!((short.code, short.stderr.as_str()), (0, ""));
    assert_eq!(short.stdout, run.stdout);
}

#[test]
fn fam_version_prints_the_version_outside_a_project() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["--version"]);
    assert_eq!(
        (run.code, run.stdout.as_str(), run.stderr.as_str()),
        (
            0,
            format!("fam {}\n", env!("CARGO_PKG_VERSION")).as_str(),
            ""
        )
    );
}

#[test]
fn only_fam_takes_version() {
    let dir = tempfile::tempdir().unwrap();
    for command in ["check", "fmt"] {
        let run = fam(dir.path(), &[command, "--version"]);
        assert_eq!((run.code, run.stdout.as_str()), (2, ""));
        assert!(
            run.stderr
                .starts_with(&format!("fam: unknown option `--version` for `{command}`.")),
            "{}",
            run.stderr
        );
    }
}

#[test]
fn fam_has_no_short_version_and_no_other_short_options() {
    let dir = tempfile::tempdir().unwrap();
    let run = fam(dir.path(), &["-V"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("fam_unknown_option", run.stderr);
    for option in ["-v", "-x", "-", "-help", "-H"] {
        let run = fam(dir.path(), &[option]);
        assert_eq!((run.code, run.stdout.as_str()), (2, ""));
        assert!(
            run.stderr
                .starts_with(&format!("fam: unknown option `{option}`.")),
            "{}",
            run.stderr
        );
    }
}

#[test]
fn a_near_option_names_help() {
    let dir = tempfile::tempdir().unwrap();
    for args in [
        ["--hepl"].as_slice(),
        &["check", "--hepl"],
        &["fmt", "--hepl"],
    ] {
        let run = fam(dir.path(), args);
        assert_eq!((run.code, run.stdout.as_str()), (2, ""));
        assert!(
            run.stderr.contains("Did you mean `--help`?"),
            "{}",
            run.stderr
        );
    }
}

#[test]
fn help_and_version_answer_when_read_and_later_words_are_not_read() {
    let dir = tempfile::tempdir().unwrap();
    let fam_help = fam(dir.path(), &["--help"]).stdout;
    let check_help = fam(dir.path(), &["check", "--help"]).stdout;
    let fmt_help = fam(dir.path(), &["fmt", "--help"]).stdout;
    let version = fam(dir.path(), &["--version"]).stdout;
    for (args, expected) in [
        (vec!["check", "--json", "--help"], &check_help),
        (vec!["check", "--help", "extra"], &check_help),
        (vec!["check", "--help", "--frobnicate"], &check_help),
        (vec!["check", "-h", "--json"], &check_help),
        (vec!["fmt", "--help", "extra"], &fmt_help),
        (vec!["--help", "check"], &fam_help),
        (vec!["--help", "--frobnicate"], &fam_help),
        (vec!["-h", "chekc"], &fam_help),
        (vec!["--version", "check"], &version),
        (vec!["--help", "--version"], &fam_help),
        (vec!["--version", "--help"], &version),
    ] {
        let run = fam(dir.path(), &args);
        assert_eq!(
            (run.code, run.stdout.as_str(), run.stderr.as_str()),
            (0, expected.as_str(), ""),
            "{args:?}"
        );
    }
}

#[test]
fn a_wrong_word_before_help_is_still_the_error() {
    let dir = tempfile::tempdir().unwrap();
    for (args, message) in [
        (
            vec!["check", "--frobnicate", "--help"],
            "unknown option `--frobnicate` for `check`",
        ),
        (
            vec!["check", "extra", "--help"],
            "`check` takes no arguments, but got `extra`",
        ),
        (
            vec!["fmt", "extra", "--help"],
            "`fmt` takes no arguments, but got `extra`",
        ),
        (vec!["chekc", "--help"], "unknown command `chekc`"),
        (vec!["chekc", "--version"], "unknown command `chekc`"),
        (
            vec!["--frobnicate", "--help"],
            "unknown option `--frobnicate`",
        ),
        (
            vec!["fmt", "--frobnicate", "--help"],
            "unknown option `--frobnicate` for `fmt`",
        ),
        (
            vec!["fmt", "--version", "--help"],
            "unknown option `--version` for `fmt`",
        ),
    ] {
        let run = fam(dir.path(), &args);
        assert_eq!((run.code, run.stdout.as_str()), (2, ""), "{args:?}");
        assert!(run.stderr.contains(message), "{args:?}: {}", run.stderr);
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
fn fmt_takes_only_help_and_no_arguments() {
    let text = b"// Says hello.  \n";
    let dir = project(&[("hello.fam", text)]);
    let hello = dir.path().join("hello.fam");

    let run = fam(dir.path(), &["fmt", "--check"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("fmt_unknown_option", run.stderr);
    let run = fam(dir.path(), &["fmt", "hello.fam"]);
    assert_eq!((run.code, run.stdout.as_str()), (2, ""));
    insta::assert_snapshot!("fmt_takes_no_arguments", run.stderr);
    for (args, message) in [
        (
            ["fmt", "-", "hello.fam"],
            "fam: unknown option `-` for `fmt`. Run `fam check` to see which files `fmt` would change, or `fam fmt` alone or with an option: `--help`.\n",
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
            "fam: unknown option `--check` for `fmt`. Run `fam check` to see which files `fmt` would change, or `fam fmt` alone or with an option: `--help`.\n"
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
