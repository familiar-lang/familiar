use std::path::Path;

use tempfile::TempDir;

use super::{check_project_file, find};
use crate::problems::{Code, Position};
use crate::tests::{language_line, project};

/// A temporary project with each folder in `folders`, and each file in `files` holding the language line.
fn layout(folders: &[&str], files: &[&str]) -> TempDir {
    let line = format!("{}\n", language_line());
    let files: Vec<(&str, &[u8])> = files.iter().map(|file| (*file, line.as_bytes())).collect();
    let dir = project(&files);
    for folder in folders {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    dir
}

/// Each problem `check_project_file` finds in `bytes`, as its code and position, sorted.
fn found(bytes: impl AsRef<[u8]>) -> Vec<(Code, Option<Position>)> {
    let mut found: Vec<_> = check_project_file(bytes.as_ref())
        .iter()
        .map(|problem| (problem.code(), problem.position()))
        .collect();
    found.sort();
    found
}

fn at(line: usize, column: usize) -> Position {
    Position::new(line, column)
}

#[test]
fn find_returns_the_nearest_folder_holding_fam_project() {
    let dir = layout(&["inner/deep"], &["fam.project", "inner/fam.project"]);
    let found = find(&dir.path().join("inner/deep")).unwrap();
    assert_eq!(found, Some(dir.path().join("inner")));
}

#[test]
fn a_folder_named_fam_project_doesnt_make_a_project() {
    let dir = layout(&["a/fam.project"], &["fam.project"]);
    let found = find(&dir.path().join("a")).unwrap();
    assert_eq!(found, Some(dir.path().to_path_buf()));
}

#[test]
fn fam_project_matches_its_name_exactly() {
    let dir = layout(&["a"], &["fam.project", "a/Fam.Project"]);
    let found = find(&dir.path().join("a")).unwrap();
    assert_eq!(found, Some(dir.path().to_path_buf()));
}

#[cfg(unix)]
fn link_file(target: &Path, link: &Path) {
    std::os::unix::fs::symlink(target, link).unwrap();
}

#[cfg(windows)]
fn link_file(target: &Path, link: &Path) {
    std::os::windows::fs::symlink_file(target, link).unwrap();
}

#[test]
fn a_dangling_link_named_fam_project_makes_a_project() {
    let dir = layout(&["a"], &["fam.project"]);
    let a = dir.path().join("a");
    link_file(&a.join("missing"), &a.join("fam.project"));
    assert_eq!(find(&a).unwrap(), Some(a));
}

#[cfg(unix)]
fn set_mode(path: &Path, mode: u32) {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(mode)).unwrap();
}

#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "the test checks that the folder really can't be listed"
)]
fn can_list(path: &Path) -> bool {
    std::fs::read_dir(path).is_ok()
}

#[cfg(unix)]
#[test]
fn find_fails_when_the_start_folder_cant_be_listed() {
    let dir = layout(&["start"], &["fam.project"]);
    let start = dir.path().join("start");
    set_mode(&start, 0o000);
    let listed = can_list(&start);
    let found = find(&start);
    set_mode(&start, 0o755);
    assert!(
        !listed,
        "the tests that take away read access can't run as root"
    );
    let error = found.unwrap_err().to_string();
    assert!(error.contains("can't list the current folder"), "{error}");
}

#[cfg(unix)]
#[test]
fn an_ancestor_that_cant_be_listed_holds_no_project() {
    let dir = layout(&["closed/start"], &["fam.project"]);
    let closed = dir.path().join("closed");
    set_mode(&closed, 0o300);
    let listed = can_list(&closed);
    let found = find(&closed.join("start"));
    set_mode(&closed, 0o755);
    assert!(
        !listed,
        "the tests that take away read access can't run as root"
    );
    assert_eq!(found.unwrap(), Some(dir.path().to_path_buf()));
}

#[test]
fn language_0_1_is_clean() {
    let line = language_line();
    for text in [
        format!("{line}\n"),
        line.clone(),
        format!("\n\n{line}\n\n"),
        format!("{line}  \t\n"),
        format!("{line}\r\n"),
        format!("\u{feff}{line}\n"),
        format!("{line}\nproblems https://example.com/problems/\n"),
    ] {
        let problems = found(&text);
        assert!(problems.is_empty(), "{text:?} gave {problems:?}");
    }
}

#[test]
fn a_missing_language_line_is_a_problem() {
    let version = super::LANGUAGE_VERSION;
    for text in [
        String::new(),
        "problems https://example.com/problems/\n".to_owned(),
        format!("languag {version}\n"),
        format!("language={version}\n"),
    ] {
        assert_eq!(found(&text), [(Code::LanguageLine, None)], "{text:?}");
    }
}

#[test]
fn a_wrong_language_line_is_a_problem() {
    let line = language_line();
    for (text, column) in [
        (format!("{line}.0\n"), 10),
        ("language 0.2\n".to_owned(), 10),
        ("language\n".to_owned(), 1),
        (format!("{line} extra\n"), 10),
        ("\u{feff}language 0.2\n".to_owned(), 10),
        ("  language\t\t0.2\n".to_owned(), 13),
        ("  language\n".to_owned(), 3),
    ] {
        assert_eq!(
            found(&text),
            [(Code::LanguageLine, Some(at(1, column)))],
            "{text:?}"
        );
    }
}

#[test]
fn a_second_language_line_is_a_problem() {
    let line = language_line();
    assert_eq!(
        found(format!("{line}\n{line}\n")),
        [(Code::LanguageLine, Some(at(2, 1)))]
    );
    assert_eq!(
        found(format!("{line}\n\n  language 0.2\n")),
        [(Code::LanguageLine, Some(at(3, 3)))]
    );
    assert_eq!(
        found(format!("language 0.2\n{line}\n{line}\n")),
        [
            (Code::LanguageLine, Some(at(1, 10))),
            (Code::LanguageLine, Some(at(2, 1))),
            (Code::LanguageLine, Some(at(3, 1))),
        ]
    );
}

#[cfg(unix)]
#[expect(
    clippy::disallowed_methods,
    reason = "the test checks that the file really can't be read"
)]
fn can_read(path: &Path) -> bool {
    std::fs::read(path).is_ok()
}

#[cfg(unix)]
#[test]
fn an_unreadable_project_file_is_a_tool_error() {
    let dir = layout(&[], &["fam.project"]);
    let file = dir.path().join("fam.project");
    set_mode(&file, 0o000);
    let readable = can_read(&file);
    let read = super::read(dir.path());
    set_mode(&file, 0o644);
    assert!(
        !readable,
        "the tests that take away read access can't run as root"
    );
    let error = read.err().unwrap().to_string();
    assert!(error.contains("`fam.project`"), "{error}");
}

#[test]
fn a_project_file_that_isnt_utf8_is_one_problem_at_its_first_bad_byte() {
    let text = [language_line().as_bytes(), b"\n\xff\n"].concat();
    assert_eq!(found(text), [(Code::NotUtf8, Some(at(2, 1)))]);
    assert_eq!(found(b"\xff"), [(Code::NotUtf8, Some(at(1, 1)))]);
    assert_eq!(found(b"\xef\xbb"), [(Code::NotUtf8, Some(at(1, 1)))]);
    let cut_off = [language_line().as_bytes(), b"\n\xe2\x82"].concat();
    assert_eq!(found(cut_off), [(Code::NotUtf8, Some(at(2, 1)))]);
    assert_eq!(
        found(b"\xef\xbb\xbf\xff"),
        [(Code::NotUtf8, Some(at(1, 1)))]
    );
}
