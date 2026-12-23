use std::ffi::OsStr;
use std::path::Path;

use tempfile::TempDir;

use super::{
    Source, check_project_file, find, is_source, list, read, read_at_most, refuse_hard_links, write,
};
use crate::problems::{Code, Position};
use crate::tests::{FILE_LIMIT, bytes, language_line, link_file, link_folder, project};

/// A project, with each file in `files` holding the language line.
fn layout(folders: &[&str], files: &[&str]) -> TempDir {
    let line = format!("{}\n", language_line());
    let files: Vec<(&str, &[u8])> = files.iter().map(|file| (*file, line.as_bytes())).collect();
    let dir = project(&files);
    for folder in folders {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    dir
}

/// Each problem `check_project_file` finds in `bytes`, sorted.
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
fn a_name_that_starts_with_fam_project_makes_no_nested_project() {
    let dir = project(&[("a/fam.project.bak", b""), ("a/bad.fam", b"\xff")]);
    assert_eq!(walked(dir.path()), ["FAM0001 a/bad.fam"]);
}

#[test]
fn a_dangling_link_named_fam_project_makes_a_project() {
    let dir = layout(&["a"], &["fam.project"]);
    let a = dir.path().join("a");
    if !link_file(&a.join("missing"), &a.join("fam.project")) {
        return;
    }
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

/// Each problem `read` finds, as its code and path, sorted by path.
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

/// Holds `out.fam` and `out/inner.fam`, each a source that isn't UTF-8.
fn outside_project() -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    std::fs::create_dir(dir.path().join("out")).unwrap();
    std::fs::write(dir.path().join("out.fam"), b"\xff").unwrap();
    std::fs::write(dir.path().join("out/inner.fam"), b"\xff").unwrap();
    dir
}

#[test]
fn a_name_is_a_source_by_its_exact_extension() {
    for (name, source) in [
        ("x.fam", true),
        ("lib", false),
        ("LICENSE", false),
        ("foo.", false),
        ("a.fam.bak", false),
        ("a.xfam", false),
        ("A.FAM", false),
        ("README.md", false),
        ("a.famx", false),
        ("x.fam2", false),
    ] {
        let name = OsStr::new(name);
        assert_eq!(is_source(name), source, "{name:?}");
    }
}

#[test]
fn the_walk_takes_names_in_byte_order_so_capitals_come_first() {
    let dir = project(&[("a/x.fam", b"// a\n"), ("B/x.fam", b"// b\n")]);
    let paths: Vec<_> = read(dir.path())
        .unwrap()
        .sources
        .into_iter()
        .map(|source| source.path)
        .collect();
    assert_eq!(paths, ["B/x.fam", "a/x.fam"]);
}

#[test]
fn the_walk_reads_every_folder_of_a_wide_tree() {
    let names: Vec<_> = (0..100).map(|n| format!("f{n:03}/bad.fam")).collect();
    let files: Vec<(&str, &[u8])> = names
        .iter()
        .map(|name| (name.as_str(), &b"\xff"[..]))
        .collect();
    let dir = project(&files);
    let expected: Vec<_> = names.iter().map(|name| format!("FAM0001 {name}")).collect();
    assert_eq!(walked(dir.path()), expected);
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
    assert_eq!(walked(root), ["FAM0001 bad.fam", "FAM0001 linked/x.fam"]);
    if !link_file(&root.join("gone"), &root.join(".gone.fam")) {
        return;
    }
    link_file(&root.join("gone"), &root.join("linked/fam.project"));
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
    link_folder(&out.join("out"), &root.join("lib"));
    assert_eq!(walked(root), ["FAM0001 bad.fam"]);
    if !link_file(&out.join("out.fam"), &root.join("src.fam")) {
        return;
    }
    link_file(&out.join("out.fam"), &root.join("LICENSE"));
    link_file(&out.join("out.fam"), &root.join("README.md"));
    link_file(&root.join("missing"), &root.join("gone"));
    assert_eq!(walked(root), ["FAM0001 bad.fam", "FAM0003 src.fam"]);
}

#[test]
fn a_link_in_a_folder_is_named_by_its_path() {
    let outside = outside_project();
    let dir = project(&[("sub/bad.fam", b"\xff")]);
    if !link_file(
        &outside.path().join("out.fam"),
        &dir.path().join("sub/src.fam"),
    ) {
        return;
    }
    assert_eq!(
        walked(dir.path()),
        ["FAM0001 sub/bad.fam", "FAM0003 sub/src.fam"]
    );
}

#[test]
fn a_linked_folder_that_holds_fam_project_is_still_a_problem() {
    let elsewhere = project(&[("bad.fam", b"\xff")]);
    let dir = project(&[("bad.fam", b"\xff")]);
    link_folder(elsewhere.path(), &dir.path().join("pkg.fam"));
    assert_eq!(walked(dir.path()), ["FAM0001 bad.fam", "FAM0003 pkg.fam"]);
}

#[test]
fn a_linked_project_file_is_one_problem_and_isnt_read() {
    let outside = outside_project();
    let dir = project(&[("bad.fam", b"\xff")]);
    let project_file = dir.path().join("fam.project");
    std::fs::remove_file(&project_file).unwrap();
    if !link_file(&outside.path().join("out.fam"), &project_file) {
        return;
    }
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

#[test]
fn only_a_source_that_isnt_read_counts_as_missing() {
    let all_read = |dir: &TempDir| read(dir.path()).unwrap().all_read;
    let over = vec![b'\n'; FILE_LIMIT + 1];
    for (path, bytes, expected) in [
        ("bad.fam", &b"\xff"[..], false),
        ("big.fam", &over, false),
        ("good.fam", b"// Good.\n", true),
        ("fam.project", b"language 9\n", true),
        ("fam.project", b"\xff", true),
    ] {
        assert_eq!(all_read(&project(&[(path, bytes)])), expected, "{path}");
    }
    let outside = outside_project();
    let dir = project(&[]);
    link_folder(&outside.path().join("out"), &dir.path().join("lib"));
    assert!(all_read(&dir), "beside a linked folder");
    if link_file(
        &outside.path().join("out.fam"),
        &dir.path().join("linked.fam"),
    ) {
        assert!(!all_read(&dir), "linked.fam");
    }
}

/// Each source's path that `read` gives, and whether its text is `text`. A `bool`, so a failure doesn't print a text of 4 MiB.
fn read_sources(root: &Path, text: &str) -> Vec<(String, bool)> {
    read(root)
        .unwrap()
        .sources
        .into_iter()
        .map(|source| (source.path, source.text == text))
        .collect()
}

#[test]
fn a_file_at_the_limit_is_read_and_one_byte_more_is_a_problem() {
    let comment = format!("// {}\n", "x".repeat(FILE_LIMIT - 4));
    let mut over = vec![b'\n'; FILE_LIMIT + 1];
    over[0] = 0xff;
    let sources = project(&[("a.fam", &over), ("b.fam", comment.as_bytes())]);
    assert_eq!(walked(sources.path()), ["FAM0007 a.fam"]);
    assert_eq!(
        read_sources(sources.path(), &comment),
        [("b.fam".to_owned(), true)]
    );

    let mut project_file = format!("{}\n", language_line()).into_bytes();
    project_file.resize(FILE_LIMIT, b'\n');
    let project_at_limit = project(&[("fam.project", &project_file)]);
    assert_eq!(walked(project_at_limit.path()), Vec::<String>::new());

    let small = "// Small.\n";
    let project_over = project(&[
        ("fam.project", &vec![b'\n'; FILE_LIMIT + 1]),
        ("small.fam", small.as_bytes()),
    ]);
    assert_eq!(walked(project_over.path()), ["FAM0007 fam.project"]);
    assert_eq!(
        read_sources(project_over.path(), small),
        [("small.fam".to_owned(), true)]
    );
}

#[test]
fn a_file_over_the_limit_in_a_folder_is_named_by_its_path() {
    let dir = project(&[("sub/a.fam", &vec![b'\n'; FILE_LIMIT + 1])]);
    assert_eq!(walked(dir.path()), ["FAM0007 sub/a.fam"]);
}

/// `name` needn't be valid UTF-8.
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
    link_file(&link.path().join("gone"), &named(link.path(), b"\xff.fam"));
    assert_eq!(error(&link), message("\u{fffd}.fam"));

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

#[cfg(unix)]
fn closed_error(folders: &[&str], files: &[&str], closed: &[&str]) -> Option<String> {
    closed_read(&layout(folders, files), closed)
}

/// The tool error `read` gives after taking away all access to each of `closed`.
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
    let (sent, got) = std::sync::mpsc::channel();
    let root = dir.path().to_owned();
    std::thread::spawn(move || sent.send(walked(&root)).unwrap());
    // Opening a fifo waits for a writer, so a walk that opens it never ends.
    let codes = got
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("the walk opened the fifo");
    assert_eq!(codes, ["FAM0001 bad.fam"]);
}

/// A handle that shares nothing stands for a file the system won't open, such as a socket file.
#[cfg(windows)]
#[test]
fn a_source_the_system_wont_open_is_a_tool_error() {
    use std::os::windows::fs::OpenOptionsExt;
    let dir = project(&[("a.fam", OLD)]);
    #[expect(
        clippy::disallowed_methods,
        reason = "the test holds the source open so that nothing else can open it"
    )]
    let held = std::fs::File::options()
        .read(true)
        .share_mode(0)
        .open(dir.path().join("a.fam"))
        .unwrap();
    let error = read_error(dir.path());
    drop(held);
    assert_eq!(error, Some(cant("read", "a.fam")));
}

#[cfg(windows)]
#[test]
fn a_drive_path_and_a_share_become_literal() {
    for (path, literal) in [
        (r"C:\a\b", r"\\?\C:\a\b"),
        (r"\\server\share\a", r"\\?\UNC\server\share\a"),
        (r"\\?\C:\a", r"\\?\C:\a"),
    ] {
        assert_eq!(
            super::literal(Path::new(path)).as_os_str(),
            literal,
            "{path}"
        );
    }
}

/// `dir` in the `\\?\` form, which Windows takes as written, so a name joined to it may end in a dot or a space.
#[cfg(windows)]
fn as_written(dir: &Path) -> std::path::PathBuf {
    let mut path = std::ffi::OsString::from(r"\\?\");
    path.push(dir);
    path.into()
}

#[cfg(windows)]
fn project_as_written(files: &[(&str, &[u8])]) -> TempDir {
    let dir = project(&[]);
    let root = as_written(dir.path());
    for (path, bytes) in files {
        let path = root.join(path);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, bytes).unwrap();
    }
    dir
}

#[cfg(windows)]
#[test]
fn a_folder_whose_name_ends_in_a_dot_or_a_space_is_read_by_that_name() {
    let dir = project_as_written(&[
        ("sub/a.fam", b"// a\n"),
        ("sub./b.fam", b"\xff"),
        ("sub /c.fam", b"\xff"),
    ]);
    assert_eq!(
        walked(dir.path()),
        ["FAM0001 sub /c.fam", "FAM0001 sub./b.fam"]
    );
}

#[cfg(windows)]
#[test]
fn a_device_name_with_an_extension_is_a_plain_file() {
    let dir = project_as_written(&[
        ("con.fam", b"\xff"),
        ("nul.fam", b"\xff"),
        ("com1.fam", b"\xff"),
    ]);
    assert_eq!(
        walked(dir.path()),
        ["FAM0001 com1.fam", "FAM0001 con.fam", "FAM0001 nul.fam"]
    );
}

const OLD: &[u8] = b"// old\n";
const NEW: &str = "// new\n";

fn read_source_at(root: &Path, path: &str) -> Source {
    read(root)
        .unwrap()
        .sources
        .into_iter()
        .find(|source| source.path == path)
        .unwrap()
}

fn sorted_names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = list(dir)
        .unwrap()
        .into_iter()
        .map(|(name, _)| name.into_string().unwrap())
        .collect();
    names.sort();
    names
}

fn write_error(root: &Path, source: &Source, text: &str) -> Option<String> {
    write(root, source, text)
        .err()
        .map(|error| error.to_string())
}

fn cant_write(path: &str) -> String {
    format!("fam: can't write `{path}`. Check that you can write it, then run `fam` again.")
}

#[cfg(windows)]
fn put_back(path: &str) -> String {
    format!(
        "fam: `{path}` couldn't be written, so its old text was put back. Check that no other program has it open, then run `fam` again."
    )
}

fn hard_link(path: &str) -> String {
    format!(
        "fam: `{path}` has another hard link, and `fam` never writes through one. Remove its other hard link, then run `fam` again."
    )
}

#[cfg(unix)]
#[expect(clippy::disallowed_methods, reason = "the test reads the mode")]
fn mode(path: &Path) -> u32 {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(path).unwrap().permissions().mode() & 0o7777
}

#[cfg(unix)]
#[expect(clippy::disallowed_methods, reason = "the test reads the group")]
fn group(path: &Path) -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).unwrap().gid()
}

#[cfg(target_os = "linux")]
#[expect(clippy::disallowed_methods, reason = "the test reads the owner")]
fn owner(path: &Path) -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).unwrap().uid()
}

#[cfg(unix)]
fn user_groups() -> Vec<u32> {
    let output = std::process::Command::new("id").arg("-G").output().unwrap();
    assert!(output.status.success(), "id failed");
    String::from_utf8(output.stdout)
        .unwrap()
        .split_whitespace()
        .map(|id| id.parse().unwrap())
        .collect()
}

#[cfg(windows)]
fn hide(path: &Path) {
    let hidden = std::process::Command::new("attrib")
        .arg("+h")
        .arg(path)
        .status()
        .unwrap();
    assert!(hidden.success(), "attrib failed");
}

#[cfg(windows)]
#[expect(clippy::disallowed_methods, reason = "the test reads the attributes")]
fn is_hidden(path: &Path) -> bool {
    use std::os::windows::fs::MetadataExt;
    const FILE_ATTRIBUTE_HIDDEN: u32 = 2;
    std::fs::metadata(path).unwrap().file_attributes() & FILE_ATTRIBUTE_HIDDEN != 0
}

#[test]
fn write_replaces_the_whole_file() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let sub = dir.path().join("sub");
    let file = sub.join("x.fam");
    #[cfg(unix)]
    set_mode(&file, 0o755);
    #[cfg(windows)]
    hide(&file);
    let source = read_source_at(dir.path(), "sub/x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(sorted_names(&sub), ["x.fam"]);
    #[cfg(unix)]
    assert_eq!(mode(&file), 0o755);
    #[cfg(windows)]
    assert!(is_hidden(&file));
}

#[cfg(unix)]
#[test]
fn write_keeps_the_sources_group() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    let made = group(&file);
    let Some(other) = user_groups().into_iter().find(|id| *id != made) else {
        panic!(
            "the test's user is in no group but {made}: run it as a user in a second group, such as with `--group-add` in Docker"
        );
    };
    std::os::unix::fs::chown(&file, None, Some(other)).unwrap();
    set_mode(&file, 0o750);
    let source = read_source_at(dir.path(), "sub/x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(group(&file), other);
    assert_eq!(mode(&file), 0o750);
}

#[test]
fn a_shorter_text_leaves_nothing_of_the_old() {
    let dir = project(&[("x.fam", b"// old, and longer than the new\n")]);
    let file = dir.path().join("x.fam");
    let source = read_source_at(dir.path(), "x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
}

#[cfg(unix)]
#[test]
fn a_source_in_a_folder_nothing_can_be_added_to_is_written() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let sub = dir.path().join("sub");
    let file = sub.join("x.fam");
    let source = read_source_at(dir.path(), "sub/x.fam");
    set_mode(&sub, 0o555);
    let made = std::fs::write(sub.join("made.txt"), b"").is_ok();
    let error = write_error(dir.path(), &source, NEW);
    set_mode(&sub, 0o755);
    assert!(
        !made,
        "the tests that take away write access can't run as root"
    );
    assert_eq!(error, None);
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(sorted_names(&sub), ["x.fam"]);
}

#[cfg(target_os = "linux")]
const ACCESS_LIST_ATTRIBUTE: &str = "system.posix_acl_access";

/// The size of the largest extended attribute Linux stores, in bytes.
#[cfg(target_os = "linux")]
const ATTRIBUTE_LIMIT: usize = 65_536;

// The tags of a list's entries, as Linux stores them.
#[cfg(target_os = "linux")]
const OWNER: u16 = 0x01;
#[cfg(target_os = "linux")]
const NAMED_USER: u16 = 0x02;
#[cfg(target_os = "linux")]
const GROUP: u16 = 0x04;
#[cfg(target_os = "linux")]
const MASK: u16 = 0x10;
#[cfg(target_os = "linux")]
const OTHER: u16 = 0x20;

/// The id of an entry that names no user or group.
#[cfg(target_os = "linux")]
const NO_ID: u32 = u32::MAX;

/// A list as Linux stores it, from its entries, each a tag, its permissions and an id, in order of tag and then id.
#[cfg(target_os = "linux")]
fn stored(entries: &[(u16, u16, u32)]) -> Vec<u8> {
    let mut list = 2_u32.to_le_bytes().to_vec();
    for (tag, permissions, id) in entries {
        list.extend(tag.to_le_bytes());
        list.extend(permissions.to_le_bytes());
        list.extend(id.to_le_bytes());
    }
    list
}

/// A list that gives the user `me` an entry of its own, the group no permissions and the mask `rw-`.
#[cfg(target_os = "linux")]
fn list_naming(me: u32) -> Vec<u8> {
    stored(&[
        (OWNER, 6, NO_ID),
        (NAMED_USER, 6, me),
        (GROUP, 0, NO_ID),
        (MASK, 6, NO_ID),
        (OTHER, 0, NO_ID),
    ])
}

#[cfg(target_os = "linux")]
const NO_LISTS: &str = "the tests that give a file an access list need a temporary folder on a file system that keeps them, such as ext4";

#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_methods,
    reason = "the test opens a file to give it a list"
)]
fn give_list(path: &Path, list: &[u8]) {
    let file = std::fs::File::open(path).unwrap();
    rustix::fs::fsetxattr(
        &file,
        ACCESS_LIST_ATTRIBUTE,
        list,
        rustix::fs::XattrFlags::empty(),
    )
    .expect(NO_LISTS);
}

/// The file at `path` must have an access list.
#[cfg(target_os = "linux")]
fn list_of(path: &Path) -> Vec<u8> {
    let mut list = vec![0; ATTRIBUTE_LIMIT];
    let len = match rustix::fs::getxattr(path, ACCESS_LIST_ATTRIBUTE, &mut list) {
        Ok(len) => len,
        Err(rustix::io::Errno::NODATA) => panic!("the file has no access list"),
        Err(error) => panic!("{NO_LISTS}: {error}"),
    };
    list.truncate(len);
    list
}

/// A list its folder doesn't give, so a new file in the folder wouldn't have it.
#[cfg(target_os = "linux")]
#[test]
fn a_rewritten_source_keeps_its_access_list() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    give_list(&file, &list_naming(owner(dir.path())));
    let list = list_of(&file);
    let source = read_source_at(dir.path(), "sub/x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(list_of(&file), list);
}

#[test]
fn a_hard_link_outside_keeps_its_bytes() {
    let outside = tempfile::tempdir().unwrap();
    let out = outside.path().join("x.fam");
    std::fs::write(&out, OLD).unwrap();
    let dir = project(&[]);
    let file = dir.path().join("x.fam");
    std::fs::hard_link(&out, &file).unwrap();
    let source = read_source_at(dir.path(), "x.fam");
    assert_eq!(
        write_error(dir.path(), &source, NEW),
        Some(hard_link("x.fam"))
    );
    assert_eq!(bytes(&file), OLD);
    assert_eq!(bytes(&out), OLD);
}

#[test]
fn a_source_with_another_hard_link_inside_the_project_isnt_written() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    let other = dir.path().join("y.fam");
    std::fs::hard_link(&file, &other).unwrap();
    let source = read_source_at(dir.path(), "sub/x.fam");
    assert_eq!(
        write_error(dir.path(), &source, NEW),
        Some(hard_link("sub/x.fam"))
    );
    assert_eq!(bytes(&file), OLD);
    assert_eq!(bytes(&other), OLD);
}

#[test]
fn a_hard_linked_source_that_also_changed_gives_the_hard_links_message() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    let other = dir.path().join("y.fam");
    std::fs::hard_link(&file, &other).unwrap();
    let source = read_source_at(dir.path(), "sub/x.fam");
    let changed = b"// changed\n";
    std::fs::write(&other, changed).unwrap();
    assert_eq!(
        write_error(dir.path(), &source, NEW),
        Some(hard_link("sub/x.fam"))
    );
    assert_eq!(bytes(&file), changed);
    assert_eq!(bytes(&other), changed);
}

/// Another program holds the source mapped, so Windows refuses to shorten it once the new text is in.
#[cfg(windows)]
#[test]
fn a_failed_write_puts_the_old_text_back() {
    use std::io::BufRead;
    let old = b"// old, and longer than the new\n";
    let dir = project(&[("sub/x.fam", old)]);
    let file = dir.path().join("sub/x.fam");
    let source = read_source_at(dir.path(), "sub/x.fam");
    let script = "$ErrorActionPreference = 'Stop'; \
        $stream = [IO.FileStream]::new($env:MAPPED, 'Open', 'Read', 'ReadWrite, Delete'); \
        $map = [IO.MemoryMappedFiles.MemoryMappedFile]::CreateFromFile($stream, [NullString]::Value, 0, 'Read', $null, 'None', $true); \
        $view = $map.CreateViewAccessor(0, 0, 'Read'); \
        'mapped'; \
        [Console]::In.ReadToEnd() | Out-Null";
    let mut mapper = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-Command", script])
        .env("MAPPED", &file)
        .stdin(std::process::Stdio::piped())
        .stdout(std::process::Stdio::piped())
        .spawn()
        .unwrap();
    let mut line = String::new();
    std::io::BufReader::new(mapper.stdout.as_mut().unwrap())
        .read_line(&mut line)
        .unwrap();
    assert_eq!(
        line.trim_end(),
        "mapped",
        "PowerShell didn't map the source"
    );
    let error = write_error(dir.path(), &source, NEW);
    drop(mapper.stdin.take());
    assert!(mapper.wait().unwrap().success(), "PowerShell failed");
    assert_eq!(error, Some(put_back("sub/x.fam")));
    assert_eq!(bytes(&file), old);
}

#[test]
fn a_source_whose_name_is_gone_after_the_open_isnt_written() {
    let dir = project(&[("x.fam", OLD)]);
    let path = dir.path().join("x.fam");
    #[expect(
        clippy::disallowed_methods,
        reason = "the test opens the source as `write` does"
    )]
    let file = std::fs::File::options()
        .read(true)
        .write(true)
        .open(&path)
        .unwrap();
    std::fs::remove_file(&path).unwrap();
    assert_eq!(
        refuse_hard_links(&file, "x.fam")
            .err()
            .map(|error| error.to_string())
            .as_deref(),
        Some("fam: `x.fam` changed while `fam` ran, so it wasn't written. Run `fam` again.")
    );
}

#[test]
fn a_file_that_changed_since_it_was_read_isnt_written() {
    for changed in [&b"// odd\n"[..], b"// old\n// more\n"] {
        let dir = project(&[("x.fam", OLD)]);
        let file = dir.path().join("x.fam");
        let source = read_source_at(dir.path(), "x.fam");
        std::fs::write(&file, changed).unwrap();
        assert_eq!(
            write_error(dir.path(), &source, NEW).as_deref(),
            Some("fam: `x.fam` changed while `fam` ran, so it wasn't written. Run `fam` again."),
            "{changed:?}"
        );
        assert_eq!(bytes(&file), changed);
    }
}

#[test]
fn a_text_at_the_limit_is_written_and_one_byte_more_is_a_problem() {
    let dir = project(&[("x.fam", OLD)]);
    let file = dir.path().join("x.fam");
    let source = read_source_at(dir.path(), "x.fam");
    let at_limit = "é".repeat(FILE_LIMIT / 2);
    let over = format!("{at_limit}x");
    let problem = write(dir.path(), &source, &over).unwrap().unwrap();
    assert_eq!(
        (problem.code(), problem.path(), problem.position()),
        (Code::TooLarge, "x.fam", None)
    );
    assert_eq!(bytes(&file), OLD);
    assert!(write(dir.path(), &source, &at_limit).unwrap().is_none());
    assert!(bytes(&file) == at_limit.as_bytes(), "x.fam isn't the text");
}

#[test]
fn a_text_over_the_limit_is_refused_before_the_source_is_opened() {
    let dir = project(&[("x.fam", OLD)]);
    let source = read_source_at(dir.path(), "x.fam");
    std::fs::remove_file(dir.path().join("x.fam")).unwrap();
    let over = "x".repeat(FILE_LIMIT + 1);
    let refused = write(dir.path(), &source, &over).unwrap();
    assert_eq!(refused.map(|problem| problem.code()), Some(Code::TooLarge));
}

#[test]
fn reading_stops_one_byte_past_the_limit() {
    let all: Vec<u8> = (0..100).collect();
    for (len, back) in [(9, true), (10, true), (11, false), (100, false)] {
        let read = read_at_most(&all[..len], 10).unwrap();
        assert_eq!(read, back.then(|| all[..len].to_vec()), "{len} bytes");
    }
    let mut rest = &all[..];
    read_at_most(&mut rest, 10).unwrap();
    assert_eq!(rest.len(), 89);
}

#[test]
fn a_link_on_the_path_is_a_tool_error() {
    let through_a_link = |path: &str| {
        Some(format!(
            "fam: `{path}` is reached through a link now, and `fam` never writes through one. Run `fam` again."
        ))
    };
    let outside = tempfile::tempdir().unwrap();
    let out = outside.path();
    std::fs::create_dir(out.join("sub")).unwrap();
    std::fs::write(out.join("x.fam"), OLD).unwrap();
    std::fs::write(out.join("sub/x.fam"), OLD).unwrap();

    let folder = project(&[("sub/x.fam", OLD)]);
    let source = read_source_at(folder.path(), "sub/x.fam");
    std::fs::remove_dir_all(folder.path().join("sub")).unwrap();
    link_folder(&out.join("sub"), &folder.path().join("sub"));
    assert_eq!(
        write_error(folder.path(), &source, NEW),
        through_a_link("sub/x.fam")
    );
    assert_eq!(bytes(&out.join("sub/x.fam")), OLD);
    assert_eq!(sorted_names(&out.join("sub")), ["x.fam"]);

    let deep = project(&[("a/sub/x.fam", OLD)]);
    let source = read_source_at(deep.path(), "a/sub/x.fam");
    std::fs::remove_dir_all(deep.path().join("a").join("sub")).unwrap();
    link_folder(&out.join("sub"), &deep.path().join("a").join("sub"));
    assert_eq!(
        write_error(deep.path(), &source, NEW),
        through_a_link("a/sub/x.fam")
    );
    assert_eq!(bytes(&out.join("sub/x.fam")), OLD);
    assert_eq!(sorted_names(&out.join("sub")), ["x.fam"]);

    let linked = project(&[("x.fam", OLD)]);
    let holder = tempfile::tempdir().unwrap();
    let root = holder.path().join("root");
    link_folder(linked.path(), &root);
    let source = read_source_at(&root, "x.fam");
    write(&root, &source, NEW).unwrap();
    assert_eq!(bytes(&linked.path().join("x.fam")), NEW.as_bytes());

    let file = project(&[("x.fam", OLD)]);
    let source = read_source_at(file.path(), "x.fam");
    std::fs::remove_file(file.path().join("x.fam")).unwrap();
    if !link_file(&out.join("x.fam"), &file.path().join("x.fam")) {
        return;
    }
    assert_eq!(
        write_error(file.path(), &source, NEW),
        through_a_link("x.fam")
    );
    assert_eq!(bytes(&out.join("x.fam")), OLD);
    assert_eq!(sorted_names(file.path()), ["fam.project", "x.fam"]);
}

#[cfg(windows)]
#[test]
fn a_folder_whose_name_ends_in_a_dot_or_a_space_is_written_by_that_name() {
    let dir = project_as_written(&[
        ("sub/b.fam", b"// plain\n"),
        ("sub./b.fam", b"// dot\n"),
        ("sub /b.fam", b"// space\n"),
    ]);
    let root = as_written(dir.path());
    for path in ["sub./b.fam", "sub /b.fam"] {
        let source = read_source_at(dir.path(), path);
        assert_eq!(write_error(dir.path(), &source, NEW), None, "{path}");
        assert_eq!(bytes(&root.join(path)), NEW.as_bytes(), "{path}");
    }
    assert_eq!(bytes(&root.join("sub/b.fam")), b"// plain\n");
}

#[cfg(windows)]
#[test]
fn a_folder_whose_name_ends_in_a_space_is_written_with_no_plain_folder_beside_it() {
    let dir = project_as_written(&[("sub /b.fam", OLD)]);
    let source = read_source_at(dir.path(), "sub /b.fam");
    assert_eq!(write_error(dir.path(), &source, NEW), None);
    assert_eq!(
        bytes(&as_written(dir.path()).join("sub /b.fam")),
        NEW.as_bytes()
    );
}

#[expect(
    clippy::disallowed_methods,
    reason = "the test checks that the file really can't be opened for writing"
)]
fn can_open_for_writing(path: &Path) -> bool {
    std::fs::File::options().write(true).open(path).is_ok()
}

#[expect(clippy::disallowed_methods, reason = "the test reads the permissions")]
fn set_read_only(path: &Path, read_only: bool) {
    let mut permissions = std::fs::metadata(path).unwrap().permissions();
    permissions.set_readonly(read_only);
    std::fs::set_permissions(path, permissions).unwrap();
}

#[test]
fn a_read_only_file_isnt_written() {
    let dir = project(&[("x.fam", OLD)]);
    let file = dir.path().join("x.fam");
    let source = read_source_at(dir.path(), "x.fam");
    #[cfg(unix)]
    set_mode(&file, 0o444);
    #[cfg(windows)]
    set_read_only(&file, true);
    let writable = can_open_for_writing(&file);
    let error = write_error(dir.path(), &source, NEW);
    set_read_only(&file, false);
    assert!(
        !writable,
        "the tests that take away write access can't run as root"
    );
    assert_eq!(error, Some(cant_write("x.fam")));
    assert_eq!(bytes(&file), OLD);
    assert_eq!(sorted_names(dir.path()), ["fam.project", "x.fam"]);
}

#[cfg(unix)]
#[test]
fn a_source_that_is_no_longer_a_file_isnt_written() {
    use std::os::unix::fs::FileTypeExt;
    let dir = project(&[("x.fam", OLD)]);
    let file = dir.path().join("x.fam");
    let source = read_source_at(dir.path(), "x.fam");
    std::fs::remove_file(&file).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(&file)
        .status()
        .unwrap();
    assert!(made.success(), "mkfifo failed");
    let (sent, got) = std::sync::mpsc::channel();
    let root = dir.path().to_owned();
    std::thread::spawn(move || sent.send(write_error(&root, &source, NEW)).unwrap());
    // A read of a fifo that `write` itself holds open never ends, so the test can't wait on it.
    let error = got
        .recv_timeout(std::time::Duration::from_secs(10))
        .expect("`write` read the fifo");
    assert_eq!(error, Some(cant_write("x.fam")));
    let entries = list(dir.path()).unwrap();
    let still_a_fifo = entries
        .iter()
        .any(|(name, kind)| name == "x.fam" && kind.is_fifo());
    assert!(still_a_fifo, "{entries:?}");
    assert_eq!(sorted_names(dir.path()), ["fam.project", "x.fam"]);
}
