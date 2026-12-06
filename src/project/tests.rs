use std::path::Path;

use tempfile::TempDir;

use super::find;

/// A temporary folder with each folder in `folders`, and each file in `files` holding `language 0.1`.
fn layout(folders: &[&str], files: &[&str]) -> TempDir {
    let dir = tempfile::tempdir().unwrap();
    for folder in folders {
        std::fs::create_dir_all(dir.path().join(folder)).unwrap();
    }
    for file in files {
        std::fs::write(dir.path().join(file), "language 0.1\n").unwrap();
    }
    dir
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
