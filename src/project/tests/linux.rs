use std::path::Path;

use tempfile::TempDir;

use super::{NEW, OLD, kept, mode, names, source_at, write_error, write_new_error};
use crate::project::{ATTRIBUTE_LIMIT, Kept, access_list, names_unseen, write};
use crate::tests::{bytes, project};

#[expect(clippy::disallowed_methods, reason = "the test reads the owner")]
fn owner(path: &Path) -> u32 {
    use std::os::unix::fs::MetadataExt;
    std::fs::metadata(path).unwrap().uid()
}

/// The attributes that hold a file's POSIX access list and a folder's default list for new files.
const ACCESS: &str = "system.posix_acl_access";
const DEFAULT: &str = "system.posix_acl_default";

/// The tags of a list's entries, as Linux stores them.
const OWNER: u16 = 0x01;
const NAMED_USER: u16 = 0x02;
const GROUP: u16 = 0x04;
const NAMED_GROUP: u16 = 0x08;
const MASK: u16 = 0x10;
const OTHER: u16 = 0x20;

/// The id of an entry that names no user or group.
const NO_ID: u32 = u32::MAX;

/// The ids Linux shows for an owner or group, and in a list for a named user or group, that a user namespace doesn't map.
const UNMAPPED_ID: u32 = 65_534;
const UNMAPPED_LIST_ID: u32 = u32::MAX;

/// A list as Linux stores it, from its entries, each a tag, its permissions and an id, in order of tag and then id.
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
fn list_naming(me: u32, group: u16) -> Vec<u8> {
    stored(&[
        (OWNER, 6, NO_ID),
        (NAMED_USER, 6, me),
        (GROUP, group, NO_ID),
        (MASK, 6, NO_ID),
        (OTHER, 0, NO_ID),
    ])
}

const NO_LISTS: &str = "the tests that give a file an access list need a temporary folder on a file system that keeps them, such as ext4";

/// Gives the file or folder at `path` the attribute `name` holding `list`, through an open handle.
#[expect(
    clippy::disallowed_methods,
    reason = "the test opens a file or folder to give it a list"
)]
fn give_list(path: &Path, name: &str, list: &[u8]) {
    let file = std::fs::File::open(path).unwrap();
    rustix::fs::fsetxattr(&file, name, list, rustix::fs::XattrFlags::empty()).expect(NO_LISTS);
}

/// The attribute `name` of the file or folder at `path`, or `None` when it has none.
fn list_of(path: &Path, name: &str) -> Option<Vec<u8>> {
    let mut list = vec![0; ATTRIBUTE_LIMIT];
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

#[test]
fn a_source_with_a_list_its_folder_doesnt_give_is_refused() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let file = dir.path().join("sub/x.fam");
    give_list(&file, ACCESS, &list_naming(owner(dir.path()), 0));
    assert_refused_for_its_list(&dir);
}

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

#[test]
fn a_source_with_another_list_than_its_folders_default_is_refused() {
    let dir = project(&[("sub/x.fam", OLD)]);
    let me = owner(dir.path());
    give_list(&dir.path().join("sub/x.fam"), ACCESS, &list_naming(me, 0));
    give_list(&dir.path().join("sub"), DEFAULT, &list_naming(me, 4));
    assert_refused_for_its_list(&dir);
}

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

#[test]
fn a_file_system_that_keeps_no_lists_gives_no_list() {
    #[expect(
        clippy::disallowed_methods,
        reason = "the test opens a file on a file system that keeps no lists"
    )]
    let file = std::fs::File::open("/proc/self/status").unwrap();
    assert_eq!(
        rustix::fs::fgetxattr(&file, ACCESS, &mut [0_u8; 0]).err(),
        Some(rustix::io::Errno::OPNOTSUPP),
        "the test needs `/proc` on a file system that keeps no lists"
    );
    assert_eq!(access_list(&file).unwrap(), None);
}

/// Writes the source `sub/x.fam` through `write_new` with its `Kept` changed by `change`, and checks that it was refused for `what` `fam` can't see: its bytes stay as they were, and nothing is left beside it.
fn assert_refused_as_unseen(change: impl FnOnce(&mut Kept), what: &str) {
    let dir = project(&[("sub/x.fam", OLD)]);
    let sub = dir.path().join("sub");
    let mut kept = kept(&sub.join("x.fam"));
    change(&mut kept);
    assert_eq!(
        write_new_error(&sub, &kept),
        Some(format!(
            "fam: `sub/x.fam` has {what} `fam` can't see from here, so it wasn't written. Run `fam` outside the user namespace, such as on the host, then run `fam` again."
        ))
    );
    assert_eq!(bytes(&sub.join("x.fam")), OLD);
    assert_eq!(names(&sub), ["x.fam"]);
}

#[test]
fn an_owner_fam_cant_see_is_refused() {
    assert_refused_as_unseen(|kept| kept.owner = UNMAPPED_ID, "an owner");
}

#[test]
fn a_group_fam_cant_see_is_refused() {
    assert_refused_as_unseen(|kept| kept.group = UNMAPPED_ID, "a group");
}

#[test]
fn a_named_user_fam_cant_see_is_refused() {
    let list = stored(&[
        (OWNER, 6, NO_ID),
        (NAMED_USER, 6, UNMAPPED_LIST_ID),
        (GROUP, 4, NO_ID),
        (MASK, 6, NO_ID),
        (OTHER, 0, NO_ID),
    ]);
    assert_refused_as_unseen(|kept| kept.list = Some(list), "an access list entry");
}

#[test]
fn a_named_group_fam_cant_see_is_refused() {
    let list = stored(&[
        (OWNER, 6, NO_ID),
        (GROUP, 4, NO_ID),
        (NAMED_GROUP, 6, UNMAPPED_LIST_ID),
        (MASK, 6, NO_ID),
        (OTHER, 0, NO_ID),
    ]);
    assert_refused_as_unseen(|kept| kept.list = Some(list), "an access list entry");
}

#[test]
fn only_a_named_entry_can_be_unseen() {
    for (entries, unseen) in [
        (vec![], false),
        (
            vec![
                (OWNER, 6, NO_ID),
                (GROUP, 4, NO_ID),
                (MASK, 6, NO_ID),
                (OTHER, 0, NO_ID),
            ],
            false,
        ),
        (vec![(NAMED_USER, 6, 1000)], false),
        (vec![(NAMED_GROUP, 6, 100)], false),
        (vec![(NAMED_USER, 6, UNMAPPED_LIST_ID)], true),
        (vec![(NAMED_GROUP, 6, UNMAPPED_LIST_ID)], true),
        (
            vec![
                (OWNER, 6, NO_ID),
                (NAMED_USER, 6, 1000),
                (NAMED_USER, 6, UNMAPPED_LIST_ID),
                (GROUP, 4, NO_ID),
                (NAMED_GROUP, 4, 100),
                (MASK, 6, NO_ID),
                (OTHER, 0, NO_ID),
            ],
            true,
        ),
    ] {
        assert_eq!(names_unseen(&stored(&entries)), unseen, "{entries:?}");
    }
}
