use std::ffi::OsStr;
use std::path::Path;

use tempfile::TempDir;

use super::{check_project_file, find, is_linked_source, is_source, read};
use crate::problems::{Code, Position};
use crate::tests::{language_line, link_file, link_folder, project};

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

fn cant(verb: &str, path: &str) -> String {
    format!("fam: can't {verb} `{path}`. Check that you can read it, then run `fam` again.")
}

/// The tool error `read` gives on the folder `root`.
fn read_error(root: &Path) -> Option<String> {
    read(root).err().map(|error| error.to_string())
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
    let a = dir.path().join("a");
    assert_eq!(find(&a).unwrap(), Some(dir.path().to_path_buf()));
    assert_eq!(read_error(&a), Some(cant("read", "fam.project")));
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
        line.replace(' ', "\r"),
        line.replace(' ', "\u{c}"),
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
        format!("Language {version}\n"),
        format!("language\u{b}{version}\n"),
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
    assert_eq!(
        closed_read(&project(&[]), &["fam.project"]),
        Some(cant("read", "fam.project"))
    );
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

#[test]
fn reading_a_folder_that_isnt_a_project_is_a_tool_error() {
    let dir = tempfile::tempdir().unwrap();
    assert_eq!(read_error(dir.path()), Some(cant("read", "fam.project")));
    assert_eq!(
        read_error(&dir.path().join("missing")).as_deref(),
        Some(
            "fam: can't list the project folder. Check that you can read it, then run `fam` again."
        )
    );
}

/// Each problem `read` finds in the project at `root`, as its code and path, sorted by path.
fn walked(root: &Path) -> Vec<String> {
    let mut found: Vec<_> = read(root)
        .unwrap()
        .problems
        .iter()
        .map(|problem| (problem.path().to_owned(), problem.code()))
        .collect();
    found.sort();
    found
        .into_iter()
        .map(|(path, code)| format!("{code} {path}"))
        .collect()
}

/// A folder outside any project that holds `out.fam` and `out/inner.fam`, each a source that isn't UTF-8.
fn outside_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("out")).unwrap();
    std::fs::write(dir.path().join("out.fam"), b"\xff").unwrap();
    std::fs::write(dir.path().join("out/inner.fam"), b"\xff").unwrap();
    dir
}

#[test]
fn a_name_is_a_source_by_its_exact_extension() {
    for (name, source, linked_source) in [
        ("x.fam", true, true),
        ("lib", false, true),
        ("LICENSE", false, true),
        ("foo.", false, false),
        ("a.fam.bak", false, false),
        ("a.xfam", false, false),
        ("A.FAM", false, false),
        ("README.md", false, false),
    ] {
        let name = OsStr::new(name);
        assert_eq!(
            (is_source(name), is_linked_source(name)),
            (source, linked_source),
            "{name:?}"
        );
    }
}

#[test]
fn the_walk_reads_only_fam_files() {
    let dir = project(&[
        ("bad.fam", b"\xff"),
        ("notes.txt", b"\xff"),
        ("UPPER.FAM", b"\xff"),
    ]);
    assert_eq!(walked(dir.path()), ["FAM0001 bad.fam"]);
}

#[test]
fn the_walk_skips_the_root_build_folder_dot_names_and_nested_projects() {
    let line = format!("{}\n", language_line());
    let dir = project(&[
        ("bad.fam", b"\xff"),
        ("build/x.fam", b"\xff"),
        (".git/x.fam", b"\xff"),
        (".x.fam", b"\xff"),
        ("a/.hidden/x.fam", b"\xff"),
        ("inner/fam.project", line.as_bytes()),
        ("inner/x.fam", b"\xff"),
        ("linked/x.fam", b"\xff"),
    ]);
    let root = dir.path();
    link_file(&root.join("gone"), &root.join(".gone"));
    link_file(&root.join("gone"), &root.join("linked/fam.project"));
    assert_eq!(walked(root), ["FAM0001 bad.fam"]);

    let linked_build = project(&[("bad.fam", b"\xff")]);
    let root = linked_build.path();
    link_file(&root.join("gone"), &root.join("build"));
    assert_eq!(walked(root), ["FAM0001 bad.fam"]);
}

#[test]
fn a_folder_named_fam_project_doesnt_make_a_nested_project() {
    let dir = project(&[("not_nested/fam.project/x.fam", b"\xff")]);
    assert_eq!(walked(dir.path()), ["FAM0001 not_nested/fam.project/x.fam"]);
}

#[test]
fn a_build_folder_below_the_root_is_read() {
    let dir = project(&[("a/build/x.fam", b"\xff"), ("Build/x.fam", b"\xff")]);
    assert_eq!(
        walked(dir.path()),
        ["FAM0001 Build/x.fam", "FAM0001 a/build/x.fam"]
    );
}

#[test]
fn links_are_judged_by_name_and_never_followed() {
    let outside = outside_project();
    let dir = project(&[("bad.fam", b"\xff")]);
    let (out, root) = (outside.path(), dir.path());
    link_file(&out.join("out.fam"), &root.join("src.fam"));
    link_folder(&out.join("out"), &root.join("lib"));
    link_file(&out.join("out.fam"), &root.join("LICENSE"));
    link_file(&out.join("out.fam"), &root.join("README.md"));
    link_file(&root.join("missing"), &root.join("gone"));
    assert_eq!(
        walked(root),
        [
            "FAM0003 LICENSE",
            "FAM0001 bad.fam",
            "FAM0003 gone",
            "FAM0003 lib",
            "FAM0003 src.fam",
        ]
    );
}

#[test]
fn a_linked_folder_that_holds_fam_project_is_still_a_linked_source() {
    let elsewhere = project(&[("bad.fam", b"\xff")]);
    let dir = project(&[("bad.fam", b"\xff")]);
    link_folder(elsewhere.path(), &dir.path().join("pkg"));
    assert_eq!(walked(dir.path()), ["FAM0001 bad.fam", "FAM0003 pkg"]);
}

#[test]
fn a_linked_project_file_is_one_problem_and_isnt_read() {
    let outside = outside_project();
    let dir = project(&[("bad.fam", b"\xff")]);
    let project_file = dir.path().join("fam.project");
    std::fs::remove_file(&project_file).unwrap();
    link_file(&outside.path().join("out.fam"), &project_file);
    assert_eq!(
        walked(dir.path()),
        ["FAM0001 bad.fam", "FAM0003 fam.project"]
    );
}

#[test]
fn a_source_that_isnt_utf8_is_a_problem_at_its_first_bad_byte() {
    let dir = project(&[("sub/a.fam", b"// caf\xc3\xa9\n\xff")]);
    let problems = read(dir.path()).unwrap().problems;
    let found: Vec<_> = problems
        .iter()
        .map(|problem| (problem.code(), problem.path(), problem.position()))
        .collect();
    assert_eq!(found, [(Code::NotUtf8, "sub/a.fam", Some(at(2, 1)))]);
}

#[test]
fn reading_gives_each_utf8_source_in_walk_order() {
    let dir = project(&[
        ("b.fam", b"// b\n"),
        ("a/x.fam", b"// x\r\n"),
        ("a/bad.fam", b"\xff"),
    ]);
    let project = read(dir.path()).unwrap();
    let sources: Vec<_> = project
        .sources
        .iter()
        .map(|source| (source.path.as_str(), source.text.as_str()))
        .collect();
    assert_eq!(sources, [("b.fam", "// b\n"), ("a/x.fam", "// x\r\n")]);
    let problems: Vec<_> = project
        .problems
        .iter()
        .map(|problem| (problem.code(), problem.path()))
        .collect();
    assert_eq!(problems, [(Code::NotUtf8, "a/bad.fam")]);
}

#[cfg(unix)]
#[test]
fn a_link_whose_name_ends_in_a_dot_is_skipped() {
    let dir = project(&[("bad.fam", b"\xff")]);
    link_file(&dir.path().join("gone"), &dir.path().join("foo."));
    assert_eq!(walked(dir.path()), ["FAM0001 bad.fam"]);
}

/// `name`, given as bytes that needn't be valid UTF-8, in the folder `dir`.
#[cfg(unix)]
fn named(dir: &Path, name: &[u8]) -> std::path::PathBuf {
    use std::os::unix::ffi::OsStrExt;
    dir.join(OsStr::from_bytes(name))
}

#[cfg(unix)]
#[test]
fn a_name_that_isnt_unicode_is_a_tool_error() {
    let error = |dir: &TempDir| read_error(dir.path());
    let message = |path: &str| {
        Some(format!(
            "fam: the name `{path}` isn't valid Unicode. Rename it, then run `fam` again."
        ))
    };

    let file = project(&[]);
    std::fs::write(named(file.path(), b"\xff.fam"), b"").unwrap();
    assert_eq!(error(&file), message("\u{fffd}.fam"));

    let nested = project(&[]);
    let folder = named(&nested.path().join("sub"), b"\xff");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("fam.project"), b"").unwrap();
    assert_eq!(error(&nested), message("sub/\u{fffd}"));

    let link = project(&[]);
    link_file(&link.path().join("gone"), &named(link.path(), b"\xff"));
    assert_eq!(error(&link), message("\u{fffd}"));

    let before_listing = layout(&["a"], &[]);
    std::fs::create_dir(named(before_listing.path(), b"\xff")).unwrap();
    assert_eq!(closed_read(&before_listing, &["a"]), message("\u{fffd}"));
}

#[cfg(unix)]
#[test]
fn a_skipped_entrys_name_is_never_checked() {
    let skipped = project(&[("bad.fam", b"\xff")]);
    std::fs::create_dir(named(skipped.path(), b".\xff")).unwrap();
    std::fs::write(named(skipped.path(), b"\xff.txt"), b"").unwrap();
    link_file(
        &skipped.path().join("gone"),
        &named(skipped.path(), b"\xff.md"),
    );
    assert_eq!(walked(skipped.path()), ["FAM0001 bad.fam"]);
}

/// The tool error `read` gives on a project with `folders` and `files`, after taking away all access to each of `closed`.
#[cfg(unix)]
fn closed_error(folders: &[&str], files: &[&str], closed: &[&str]) -> Option<String> {
    closed_read(&layout(folders, files), closed)
}

/// The tool error `read` gives on the project `dir`, after taking away all access to each of `closed`.
#[cfg(unix)]
fn closed_read(dir: &TempDir, closed: &[&str]) -> Option<String> {
    let paths: Vec<_> = closed.iter().map(|path| dir.path().join(path)).collect();
    for path in &paths {
        set_mode(path, 0o000);
    }
    // Each probe fails on the other kind anyway, so this holds only when access is really gone, which it never is for root.
    let denied = paths.iter().all(|path| !can_list(path) && !can_read(path));
    let error = read_error(dir.path());
    for path in &paths {
        set_mode(path, 0o755);
    }
    assert!(
        denied,
        "the tests that take away read access can't run as root"
    );
    error
}

#[cfg(unix)]
#[test]
fn an_unreadable_folder_or_file_is_a_tool_error() {
    assert_eq!(
        closed_error(&["sub/closed"], &[], &["sub/closed"]),
        Some(cant("list", "sub/closed"))
    );
    assert_eq!(
        closed_error(&["sub"], &["sub/a.fam"], &["sub/a.fam"]),
        Some(cant("read", "sub/a.fam"))
    );
}

#[cfg(unix)]
#[test]
fn the_first_tool_error_in_name_order_stops_the_walk() {
    assert_eq!(
        closed_error(&["b", "a", "c"], &[], &["b", "a", "c"]),
        Some(cant("list", "a")),
        "entries are taken in name order"
    );
    assert_eq!(
        closed_error(&["a"], &["b.fam"], &["a", "b.fam"]),
        Some(cant("read", "b.fam")),
        "a folder's files come before its subfolders"
    );
    assert_eq!(
        closed_error(&["a/z", "b"], &[], &["a/z", "b"]),
        Some(cant("list", "a/z")),
        "a subfolder is walked whole before its next sibling"
    );
    assert_eq!(
        closed_error(&["a/x", "a/y"], &[], &["a/x", "a/y"]),
        Some(cant("list", "a/x")),
        "subfolders below the project folder pop in name order too"
    );
    assert_eq!(
        closed_error(&["a"], &[], &["fam.project", "a"]),
        Some(cant("read", "fam.project")),
        "`fam.project` comes before the walk"
    );
}

#[cfg(unix)]
#[test]
fn a_fifo_named_fam_is_skipped_and_never_opened() {
    let dir = project(&[("bad.fam", b"\xff")]);
    let made = std::process::Command::new("mkfifo")
        .arg(dir.path().join("x.fam"))
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo failed");
    assert_eq!(walked(dir.path()), ["FAM0001 bad.fam"]);
}
