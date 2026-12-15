use std::ffi::OsStr;
use std::path::Path;

use tempfile::TempDir;

use super::{
    Source, check_project_file, find, is_linked_source, is_source, list, read, read_at_most, write,
};
use crate::problems::{Code, Position};
use crate::tests::{FILE_LIMIT, bytes, language_line, link_file, link_folder, project};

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

/// Each source's path that `read` gives on the project at `root`, and whether its text is `text`. A `bool`, so a failure doesn't print a text of 4 MiB.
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

const OLD: &[u8] = b"// old\n";
const NEW: &str = "// new\n";

/// The source at `path` in the project at `root`, as `read` gives it.
fn source_at(root: &Path, path: &str) -> Source {
    read(root)
        .unwrap()
        .sources
        .into_iter()
        .find(|source| source.path == path)
        .unwrap()
}

/// The names in the folder `dir`, sorted.
fn names(dir: &Path) -> Vec<String> {
    let mut names: Vec<_> = list(dir)
        .unwrap()
        .into_iter()
        .map(|(name, _)| name.into_string().unwrap())
        .collect();
    names.sort();
    names
}

/// The tool error `write` gives.
fn write_error(root: &Path, source: &Source, text: &str) -> Option<String> {
    write(root, source, text)
        .err()
        .map(|error| error.to_string())
}

fn cant_write(path: &str) -> String {
    format!(
        "fam: can't write `{path}`. Check that you can write it and its folder, then run `fam` again."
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

/// The groups the test's user is in, as `id -G` gives them.
#[cfg(unix)]
fn groups() -> Vec<u32> {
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
    let source = source_at(dir.path(), "sub/x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(names(&sub), ["x.fam"]);
    #[cfg(unix)]
    assert_eq!(mode(&file), 0o755);
    #[cfg(windows)]
    assert!(is_hidden(&file));
}

#[cfg(unix)]
#[test]
fn a_new_file_is_its_owners_alone_until_it_has_the_sources_mode() {
    let dir = project(&[("x.fam", OLD)]);
    let (new, _file) = super::make_new(&dir.path().join("x.fam")).unwrap().unwrap();
    assert_eq!(mode(&new), 0o600);
}

#[cfg(unix)]
#[test]
fn write_keeps_the_sources_group() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    let made = group(&file);
    let Some(other) = groups().into_iter().find(|id| *id != made) else {
        panic!(
            "the test's user is in no group but {made}: run it as a user in a second group, such as with `--group-add` in Docker"
        );
    };
    std::os::unix::fs::chown(&file, None, Some(other)).unwrap();
    set_mode(&file, 0o750);
    let source = source_at(dir.path(), "sub/x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(group(&file), other);
    assert_eq!(mode(&file), 0o750);
}

/// The system takes the set-user-ID bit from a file that is given an owner or a group, and an empty text clears nothing, so the bit lasts only when both came first.
#[cfg(unix)]
#[test]
fn the_new_file_gets_its_owner_and_group_before_its_mode() {
    let dir = project(&[("x.fam", OLD)]);
    let file = dir.path().join("x.fam");
    set_mode(&file, 0o4755);
    let source = source_at(dir.path(), "x.fam");
    write(dir.path(), &source, "").unwrap();
    assert_eq!(mode(&file), 0o4755);
}

/// What the new file of the source at `path` keeps of it, as `write` reads it.
#[cfg(unix)]
fn kept(path: &Path) -> super::Kept {
    super::read_source(path, u64::MAX).unwrap().0
}

/// The tool error `write_new` gives for the source `sub/x.fam` in the folder `sub`, made like `kept`.
#[cfg(unix)]
fn write_new_error(sub: &Path, kept: &super::Kept) -> Option<String> {
    super::write_new(&sub.join("x.fam"), "sub/x.fam", kept, NEW)
        .err()
        .map(|error| error.to_string())
}

/// The group is one the system refuses too, so the owner's message shows that the owner is given first.
#[cfg(unix)]
#[test]
fn an_owner_the_system_refuses_is_a_tool_error() {
    let scratch = tempfile::tempfile().unwrap();
    assert!(
        std::os::unix::fs::fchown(&scratch, Some(0), None).is_err(),
        "the tests that give an owner that isn't the user can't run as root"
    );
    let dir = project(&[("sub/x.fam", OLD)]);
    let sub = dir.path().join("sub");
    let mut kept = kept(&sub.join("x.fam"));
    kept.owner = 0;
    kept.group = 0;
    assert_eq!(
        write_new_error(&sub, &kept).as_deref(),
        Some(
            "fam: `sub/x.fam` can't keep its owner, so it wasn't written. Check that you own it, then run `fam` again."
        )
    );
    assert_eq!(bytes(&sub.join("x.fam")), OLD);
    assert_eq!(names(&sub), ["x.fam"]);
}

#[cfg(unix)]
#[test]
fn a_group_the_system_refuses_is_a_tool_error() {
    let scratch = tempfile::tempfile().unwrap();
    assert!(
        std::os::unix::fs::fchown(&scratch, None, Some(0)).is_err(),
        "the tests that give a group the user isn't in can't run as root or in group 0"
    );
    let dir = project(&[("sub/x.fam", OLD)]);
    let sub = dir.path().join("sub");
    let mut kept = kept(&sub.join("x.fam"));
    kept.group = 0;
    let error = write_new_error(&sub, &kept);
    assert_eq!(
        error.as_deref(),
        Some(
            "fam: `sub/x.fam` can't keep its group, so it wasn't written. Check that you are in its group, then run `fam` again."
        )
    );
    assert_eq!(bytes(&sub.join("x.fam")), OLD);
    assert_eq!(names(&sub), ["x.fam"]);
}

/// The attributes that hold a file's POSIX access list and a folder's default list for new files.
#[cfg(target_os = "linux")]
const ACCESS: &str = "system.posix_acl_access";
#[cfg(target_os = "linux")]
const DEFAULT: &str = "system.posix_acl_default";

/// The tags of a list's entries, as Linux stores them.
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

/// A list that gives the user `me` an entry of its own, the group the permissions `group` and the mask `rw-`, so its mode's group bits aren't its group's.
#[cfg(target_os = "linux")]
fn list_naming(me: u32, group: u16) -> Vec<u8> {
    stored(&[
        (OWNER, 6, NO_ID),
        (NAMED_USER, 6, me),
        (GROUP, group, NO_ID),
        (MASK, 6, NO_ID),
        (OTHER, 0, NO_ID),
    ])
}

#[cfg(target_os = "linux")]
const NO_LISTS: &str = "the tests that give a file an access list need a temporary folder on a file system that keeps them, such as ext4";

/// Gives the file or folder at `path` the attribute `name` holding `list`, through an open handle.
#[cfg(target_os = "linux")]
#[expect(
    clippy::disallowed_methods,
    reason = "the test opens a file or folder to give it a list"
)]
fn give_list(path: &Path, name: &str, list: &[u8]) {
    let file = std::fs::File::open(path).unwrap();
    rustix::fs::fsetxattr(&file, name, list, rustix::fs::XattrFlags::empty()).expect(NO_LISTS);
}

/// The attribute `name` of the file or folder at `path`, or `None` when it has none.
#[cfg(target_os = "linux")]
fn list_of(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut list = vec![0; super::ATTRIBUTE_LIMIT];
    match rustix::fs::getxattr(path, name, &mut list) {
        Ok(len) => {
            list.truncate(len);
            Some(list)
        }
        Err(rustix::io::Errno::NODATA) => None,
        Err(error) => panic!("{NO_LISTS}: {error}"),
    }
}

/// Writes the source `sub/x.fam` of the project `dir` and checks that it was refused for its list: its bytes and list stay as they were, and nothing is left beside it.
#[cfg(target_os = "linux")]
fn assert_refused_for_its_list(dir: &TempDir) {
    let sub = dir.path().join("sub");
    let file = sub.join("x.fam");
    let list = list_of(&file, ACCESS);
    let source = source_at(dir.path(), "sub/x.fam");
    assert_eq!(
        write_error(dir.path(), &source, NEW).as_deref(),
        Some(
            "fam: `sub/x.fam` would get a different access list, so it wasn't written. Give it the list its folder gives new files, then run `fam` again."
        )
    );
    assert_eq!(bytes(&file), OLD);
    assert_eq!(list_of(&file, ACCESS), list);
    assert_eq!(names(&sub), ["x.fam"]);
}

#[cfg(target_os = "linux")]
#[test]
fn a_source_with_a_list_its_folder_doesnt_give_is_refused() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    give_list(&file, ACCESS, &list_naming(owner(dir.path()), 0));
    assert_refused_for_its_list(&dir);
}

#[cfg(target_os = "linux")]
#[test]
fn a_source_made_in_a_folder_with_a_default_list_is_written_with_it() {
    let dir = project(&[]);
    let sub = dir.path().join("sub");
    std::fs::create_dir(&sub).unwrap();
    give_list(&sub, DEFAULT, &list_naming(owner(dir.path()), 4));
    let file = sub.join("x.fam");
    std::fs::write(&file, OLD).unwrap();
    let (list, made) = (list_of(&file, ACCESS), mode(&file));
    assert!(list.is_some(), "the source has no list from its folder");
    let source = source_at(dir.path(), "sub/x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(list_of(&file, ACCESS), list);
    assert_eq!(mode(&file), made);
}

#[cfg(target_os = "linux")]
#[test]
fn a_source_with_no_list_in_a_folder_with_a_default_list_is_refused() {
    let dir = project(&[("sub/x.fam", OLD)]);
    give_list(
        &dir.path().join("sub"),
        DEFAULT,
        &list_naming(owner(dir.path()), 4),
    );
    assert_refused_for_its_list(&dir);
}

#[cfg(target_os = "linux")]
#[test]
fn a_source_with_another_list_than_its_folders_default_is_refused() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let me = owner(dir.path());
    give_list(&dir.path().join("sub/x.fam"), ACCESS, &list_naming(me, 0));
    give_list(&dir.path().join("sub"), DEFAULT, &list_naming(me, 4));
    assert_refused_for_its_list(&dir);
}

#[cfg(target_os = "linux")]
#[test]
fn a_source_with_no_list_in_a_folder_with_none_is_written() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    assert_eq!(list_of(&dir.path().join("sub"), DEFAULT), None);
    assert_eq!(list_of(&file, ACCESS), None);
    let source = source_at(dir.path(), "sub/x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(list_of(&file, ACCESS), None);
}

#[cfg(target_os = "linux")]
#[test]
fn a_file_system_that_keeps_no_lists_gives_no_list() {
    #[expect(
        clippy::disallowed_methods,
        reason = "the test opens a file on a file system that keeps no lists"
    )]
    let file = std::fs::File::open("/proc/self/status").unwrap();
    assert_eq!(
        rustix::fs::fgetxattr(&file, "system.posix_acl_access", &mut [0_u8; 0]).err(),
        Some(rustix::io::Errno::OPNOTSUPP),
        "the test needs `/proc` on a file system that keeps no lists"
    );
    assert_eq!(super::access_list(&file).unwrap(), None);
}

#[test]
fn a_hard_link_outside_keeps_its_bytes() {
    let outside = tempfile::tempdir().unwrap();
    let out = outside.path().join("x.fam");
    std::fs::write(&out, OLD).unwrap();
    let dir = project(&[]);
    let file = dir.path().join("x.fam");
    std::fs::hard_link(&out, &file).unwrap();
    let source = source_at(dir.path(), "x.fam");
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&file), NEW.as_bytes());
    assert_eq!(bytes(&out), OLD);
}

#[test]
fn a_file_that_changed_since_it_was_read_isnt_written() {
    for changed in [&b"// odd\n"[..], b"// old\n// more\n"] {
        let dir = project(&[("x.fam", OLD)]);
        let file = dir.path().join("x.fam");
        let source = source_at(dir.path(), "x.fam");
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

    let file = project(&[("x.fam", OLD)]);
    let source = source_at(file.path(), "x.fam");
    std::fs::remove_file(file.path().join("x.fam")).unwrap();
    link_file(&out.join("x.fam"), &file.path().join("x.fam"));
    assert_eq!(
        write_error(file.path(), &source, NEW),
        through_a_link("x.fam")
    );
    assert_eq!(bytes(&out.join("x.fam")), OLD);
    assert_eq!(names(file.path()), ["fam.project", "x.fam"]);

    let folder = project(&[("sub/x.fam", OLD)]);
    let source = source_at(folder.path(), "sub/x.fam");
    std::fs::remove_dir_all(folder.path().join("sub")).unwrap();
    link_folder(&out.join("sub"), &folder.path().join("sub"));
    assert_eq!(
        write_error(folder.path(), &source, NEW),
        through_a_link("sub/x.fam")
    );
    assert_eq!(bytes(&out.join("sub/x.fam")), OLD);
    assert_eq!(names(&out.join("sub")), ["x.fam"]);

    let deep = project(&[("a/sub/x.fam", OLD)]);
    let source = source_at(deep.path(), "a/sub/x.fam");
    std::fs::remove_dir_all(deep.path().join("a").join("sub")).unwrap();
    link_folder(&out.join("sub"), &deep.path().join("a").join("sub"));
    assert_eq!(
        write_error(deep.path(), &source, NEW),
        through_a_link("a/sub/x.fam")
    );
    assert_eq!(bytes(&out.join("sub/x.fam")), OLD);
    assert_eq!(names(&out.join("sub")), ["x.fam"]);

    let linked = project(&[("x.fam", OLD)]);
    let holder = tempfile::tempdir().unwrap();
    let root = holder.path().join("root");
    link_folder(linked.path(), &root);
    let source = source_at(&root, "x.fam");
    write(&root, &source, NEW).unwrap();
    assert_eq!(bytes(&linked.path().join("x.fam")), NEW.as_bytes());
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
    let source = source_at(dir.path(), "x.fam");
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
    assert_eq!(names(dir.path()), ["fam.project", "x.fam"]);
}

/// Holds `path` open for reading, sharing reading and writing but not deleting.
#[cfg(windows)]
#[expect(clippy::disallowed_methods, reason = "the test holds the file open")]
fn hold(path: &Path) -> std::fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_SHARE_READ: u32 = 1;
    const FILE_SHARE_WRITE: u32 = 2;
    std::fs::File::options()
        .read(true)
        .share_mode(FILE_SHARE_READ | FILE_SHARE_WRITE)
        .open(path)
        .unwrap()
}

#[test]
fn a_write_that_cant_finish_leaves_the_file_whole_and_nothing_beside_it() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let sub = dir.path().join("sub");
    let file = sub.join("x.fam");
    let source = source_at(dir.path(), "sub/x.fam");
    #[cfg(unix)]
    {
        set_mode(&sub, 0o555);
        let made = std::fs::write(sub.join("made.txt"), b"").is_ok();
        let error = write_error(dir.path(), &source, NEW);
        set_mode(&sub, 0o755);
        assert!(
            !made,
            "the tests that take away write access can't run as root"
        );
        assert_eq!(error, Some(cant_write("sub/x.fam")));
    }
    #[cfg(windows)]
    {
        let held = hold(&file);
        let error = write_error(dir.path(), &source, NEW);
        drop(held);
        assert_eq!(error, Some(cant_write("sub/x.fam")));
    }
    assert_eq!(bytes(&file), OLD);
    assert_eq!(names(&sub), ["x.fam"]);
}

#[test]
fn a_leftover_at_the_temporary_name_is_passed_by() {
    let id = std::process::id();
    let (first, second) = (format!(".fam-{id}-0"), format!(".fam-{id}-1"));
    let outside = tempfile::tempdir().unwrap();
    let dir = project(&[("x.fam", OLD)]);
    let root = dir.path();
    std::fs::write(root.join(&first), b"left").unwrap();
    link_file(&outside.path().join("missing"), &root.join(&second));
    let source = source_at(root, "x.fam");
    write(root, &source, NEW).unwrap();
    assert_eq!(bytes(&root.join("x.fam")), NEW.as_bytes());
    assert_eq!(bytes(&root.join(&first)), b"left");
    assert_eq!(names(outside.path()), Vec::<String>::new());
    let entries = list(root).unwrap();
    let still_a_link = entries
        .iter()
        .any(|(name, kind)| *name == *second && kind.is_symlink());
    assert!(still_a_link, "{entries:?}");
    let mut expected = [first, second, "fam.project".to_owned(), "x.fam".to_owned()];
    expected.sort();
    assert_eq!(names(root), expected);
}

#[test]
fn a_folder_at_the_temporary_name_is_never_entered() {
    let id = std::process::id();
    let dir = project(&[("x.fam", OLD)]);
    let root = dir.path();
    let folder = root.join(format!(".fam-{id}-0"));
    std::fs::create_dir(&folder).unwrap();
    std::fs::write(folder.join("inside"), b"left").unwrap();
    let source = source_at(root, "x.fam");
    let error = write_error(root, &source, NEW);
    #[cfg(unix)]
    {
        assert_eq!(error, None);
        assert_eq!(bytes(&root.join("x.fam")), NEW.as_bytes());
    }
    #[cfg(windows)]
    {
        assert_eq!(error, Some(cant_write("x.fam")));
        assert_eq!(bytes(&root.join("x.fam")), OLD);
    }
    assert_eq!(names(&folder), ["inside"]);
    assert_eq!(bytes(&folder.join("inside")), b"left");
}

#[test]
fn with_every_temporary_name_taken_the_error_names_a_leftover() {
    let id = std::process::id();
    let dir = project(&[("sub/x.fam", OLD)]);
    let sub = dir.path().join("sub");
    let leftovers: Vec<_> = (0..10).map(|n| format!(".fam-{id}-{n}")).collect();
    for name in &leftovers {
        std::fs::write(sub.join(name), b"left").unwrap();
    }
    let source = source_at(dir.path(), "sub/x.fam");
    assert_eq!(
        write_error(dir.path(), &source, NEW),
        Some(format!(
            "fam: `sub/.fam-{id}-0` and files named like it are in the way of writing `sub/x.fam`. Check that no other `fam` runs here, delete them, then run `fam` again."
        ))
    );
    assert_eq!(bytes(&sub.join("x.fam")), OLD);
    for name in &leftovers {
        assert_eq!(bytes(&sub.join(name)), b"left", "{name}");
    }
    let mut expected = leftovers;
    expected.push("x.fam".to_owned());
    expected.sort();
    assert_eq!(names(&sub), expected);

    std::fs::remove_file(sub.join(format!(".fam-{id}-9"))).unwrap();
    write(dir.path(), &source, NEW).unwrap();
    assert_eq!(bytes(&sub.join("x.fam")), NEW.as_bytes());
}

#[cfg(unix)]
#[test]
fn a_source_that_is_no_longer_a_file_isnt_written() {
    use std::os::unix::fs::FileTypeExt;
    let dir = project(&[("x.fam", OLD)]);
    let file = dir.path().join("x.fam");
    let source = source_at(dir.path(), "x.fam");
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
    assert_eq!(names(dir.path()), ["fam.project", "x.fam"]);
}
