//! The files an active merge has written, on hand-built rows: which merged file a path is (`MergedFile::get`), what a
//! merge writes under a folder, which paths it touches, which pending changes were made since it, and how its files
//! join the pending files when it's committed or dropped (`PendingFile::flatten`).

use std::collections::{BTreeMap, HashSet};

use common::{
    auth::validation::serverurl::ServerUrl,
    db::{
        blob::BlobId,
        commit::CommitId,
        file::{FileEntry, FileId},
        onetomany::branchparents::Parent,
        op::merge::{ConflictKind, ConflictResolution, MergeConflict, MergeFile, MergeFileType},
        user::UserId,
    },
    paths::RepoPath,
    workspace::{
        activemerge::ActiveMerge,
        manytomany::pendingfile::{PendingFile, PendingFileType},
        mergedfile::{is_folder_change, MergedFile, MergedFileType, MergedPath, PreMergeFile},
        workspace::Workspace,
    },
};
use proptest::prelude::*;
use rstest::rstest;
use uuid::Uuid;

/// What the merge did to a path
#[derive(Debug, Clone, Copy, PartialEq)]
enum Merged {
    Add,
    Changed,
    Delete,
}

/// A pending change at a path
#[derive(Debug, Clone, Copy, PartialEq)]
enum Pending {
    Add,
    Changed,
    Renamed,
    RenamedAndChanged,
    Delete,
}
use Pending::*;
use common::testing::{TEST_WORKSPACE_ID, rp};

const DIR: bool = true;
const FILE: bool = false;

fn hash_id(text: &str) -> FileId {
    // FNV-1a
    let id = text.bytes().fold(0x6c62272e07bb014262b821756295c58d_u128, |hash, byte| (hash ^ byte as u128).wrapping_mul(0x0000000001000000000000000000013B));
    FileId(Uuid::from_u128(id))
}

/// The file ID a merged file at `path` has. Different from the pending one's, so a test can tell which was kept.
fn merged_id(path: &str) -> FileId {
    hash_id(&format!("merged {path}"))
}

fn pending_id(path: &str) -> FileId {
    hash_id(&format!("pending {path}"))
}

/// What the merge did at `path`. An add or a change writes a folder, or a file whose one blob is named after the path.
fn merged_file_type(path: &str, kind: Merged, is_dir: bool) -> MergedFileType {
    let file_id = merged_id(path);
    let entry = match is_dir {
        DIR => FileEntry::Directory,
        FILE => FileEntry::File(vec![BlobId::new(path.as_bytes())]),
    };
    match kind {
        Merged::Add => MergedFileType::Add { added_file_id: file_id, entry },
        Merged::Changed => MergedFileType::Changed { changed_file_id: file_id, entry },
        Merged::Delete => MergedFileType::Delete { delete_file_id: file_id, is_dir },
    }
}

fn pending_file_type(path: &str, kind: Pending) -> PendingFileType {
    let file_id = pending_id(path);
    match kind {
        Add => PendingFileType::Add,
        Changed => PendingFileType::Changed { changed_file_id: file_id },
        Renamed => PendingFileType::Renamed { renamed_file_id: file_id },
        RenamedAndChanged => PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id },
        Delete => PendingFileType::Delete { delete_file_id: file_id },
    }
}

fn merged_file(path: &str, kind: Merged, is_dir: bool) -> MergedFile {
    MergedFile {
        path: rp(path),
        merged_file_type: merged_file_type(path, kind, is_dir),
        resolution: None,
        pre_merge: None,
    }
}

fn merged(entries: &[(&str, Merged, bool)]) -> Vec<MergedFile> {
    entries.iter().map(|&(path, kind, is_dir)| merged_file(path, kind, is_dir)).collect()
}

fn pending_file(path: &str, kind: Pending, is_dir: bool, to_be_committed: bool) -> PendingFile {
    PendingFile {
        path: rp(path),
        pending_file_type: pending_file_type(path, kind),
        is_dir,
        to_be_committed,
        workspace_id: TEST_WORKSPACE_ID,
        workspace: Default::default(),
    }
}

fn pending(entries: &[(&str, Pending, bool)]) -> Vec<PendingFile> {
    entries.iter().map(|&(path, kind, is_dir)| pending_file(path, kind, is_dir, true)).collect()
}

fn sorted_by_path(mut pending_files: Vec<PendingFile>) -> Vec<PendingFile> {
    pending_files.sort_by(|a, b| a.path.cmp(&b.path));
    pending_files
}

/// A merge that added a folder with a file in it, changed a file, deleted a folder, and deleted a folder further down
fn a_merge() -> Vec<MergedFile> {
    merged(&[
        ("a.txt", Merged::Changed, FILE),
        ("n", Merged::Add, DIR),
        ("n/x", Merged::Add, FILE),
        ("d", Merged::Delete, DIR),
        ("e/f", Merged::Delete, DIR),
        ("c", Merged::Changed, DIR),
    ])
}

mod get {
    use super::*;

    #[rstest]
    #[case::a_changed_file("a.txt", Some("a.txt"))]
    #[case::an_added_folder("n", Some("n"))]
    #[case::a_file_in_an_added_folder("n/x", Some("n/x"))]
    #[case::a_deleted_folder_itself("d", Some("d"))]
    #[case::a_deleted_folder_further_down_itself("e/f", Some("e/f"))]
    #[case::a_changed_folder("c", Some("c"))]
    fn a_merged_path_is_its_merged_file(#[case] path: &str, #[case] expected: Option<&str>) {
        let merged_files = a_merge();
        match MergedFile::get(&merged_files, &rp(path)) {
            MergedPath::Merged(merged_file) => {
                assert_eq!(Some(merged_file.path.to_slash().as_str()), expected);
                assert!(std::ptr::eq(merged_file, merged_files.iter().find(|merged_file| merged_file.path == path).unwrap()), "it's the one in the list");
            },
            MergedPath::InDeletedFolder => panic!("{path} is merged, not in a deleted folder"),
            MergedPath::Unmerged => panic!("{path} is merged"),
        }
    }

    #[rstest]
    #[case::in_a_deleted_folder("d/x", "in deleted folder")]
    #[case::deep_in_a_deleted_folder("d/x/y", "in deleted folder")]
    #[case::in_a_deleted_folder_further_down("e/f/g", "in deleted folder")]
    // A folder that isn't deleted doesn't count, whatever else the merge did to it
    #[case::in_an_added_folder("n/y", "unmerged")]
    #[case::in_a_changed_folder("c/x", "unmerged")]
    #[case::in_a_changed_file("a.txt/x", "unmerged")]
    #[case::a_folder_a_deleted_one_is_in("e", "unmerged")]
    #[case::beside_a_deleted_folder("e/g", "unmerged")]
    #[case::a_name_starting_like_a_deleted_folder("d2", "unmerged")]
    #[case::in_a_folder_starting_like_a_deleted_one("d2/x", "unmerged")]
    // Only `/` separates names: elsewhere than Windows, `\` can be part of one
    #[case::a_name_starting_like_a_deleted_folder_and_a_backslash("d\\x", "unmerged")]
    #[case::beside_a_deleted_folder_starting_like_it_and_a_backslash("e/f\\g\\h", "unmerged")]
    #[case::a_name_starting_like_a_merged_file("a.txt2", "unmerged")]
    #[case::not_merged("b.txt", "unmerged")]
    fn an_unmerged_path(#[case] path: &str, #[case] expected: &str) {
        let found = match MergedFile::get(&a_merge(), &rp(path)) {
            MergedPath::Merged(merged_file) => panic!("{path} isn't merged, but got {}", merged_file.path),
            MergedPath::InDeletedFolder => "in deleted folder",
            MergedPath::Unmerged => "unmerged",
        };
        assert_eq!(found, expected);
    }

    #[test]
    fn nothing_is_merged_without_a_merge() {
        assert!(matches!(MergedFile::get(&[], &rp("a.txt")), MergedPath::Unmerged));
        assert!(matches!(MergedFile::get(&[], &rp("d/x")), MergedPath::Unmerged));
    }
}

#[rstest]
#[case::a_changed_file("a.txt", &["a.txt"])]
#[case::an_added_folder_and_whats_in_it("n", &["n", "n/x"])]
#[case::a_file_in_an_added_folder("n/x", &["n/x"])]
#[case::a_changed_folder_alone("c", &["c"])]
#[case::not_a_deleted_folder("d", &[])]
#[case::not_a_deleted_folder_further_down("e", &[])]
#[case::not_a_path_in_a_deleted_folder("d/x", &[])]
#[case::not_a_name_starting_the_same("n2", &[])]
#[case::not_a_folder_a_merged_file_is_beside("a", &[])]
#[case::not_an_unmerged_path("b.txt", &[])]
fn writes_under(#[case] path: &str, #[case] expected: &[&str]) {
    let merged_files = a_merge();
    let mut writes = MergedFile::writes_under(&merged_files, &rp(path));
    writes.sort_by(|a, b| a.0.cmp(&b.0));
    let expected = expected.iter().map(|&path| {
        let merged_file = merged_files.iter().find(|merged_file| merged_file.path == path).unwrap();
        (rp(path), merged_file.entry().unwrap().clone())
    }).collect::<Vec<_>>();
    assert_eq!(writes, expected);
}

/// Only `/` separates names: elsewhere than Windows, `\` can be part of one, so `n\x` is beside `n`, not in it
#[test]
fn writes_under_leaves_out_a_name_starting_like_it_and_a_backslash() {
    let merged_files = merged(&[("n", Merged::Add, DIR), ("n\\x", Merged::Add, FILE), ("n/y\\z", Merged::Add, FILE)]);
    let writes = MergedFile::writes_under(&merged_files, &rp("n")).into_iter().map(|(path, _)| path).collect::<Vec<_>>();
    assert_eq!(writes, ["n", "n/y\\z"]);
}

#[rstest]
#[case::a_merged_file("a.txt", true)]
#[case::an_added_folder("n", true)]
#[case::a_file_in_an_added_folder("n/x", true)]
#[case::a_deleted_folder("d", true)]
#[case::a_folder_with_a_merged_file_in_it("e", true)]
#[case::a_path_in_a_deleted_folder("d/x/y", true)]
// An added or changed folder isn't touched below what the merge wrote
#[case::a_new_path_in_an_added_folder("n/y", false)]
#[case::a_path_in_a_changed_folder("c/x", false)]
#[case::beside_a_deleted_folder("e/g", false)]
#[case::a_name_starting_like_a_merged_one("n2", false)]
#[case::a_folder_starting_like_a_merged_one("a", false)]
#[case::a_name_starting_like_a_deleted_folder_and_a_backslash("d\\x", false)]
#[case::an_unmerged_path("b.txt", false)]
fn touches(#[case] path: &str, #[case] expected: bool) {
    assert_eq!(MergedFile::touches(&a_merge(), &rp(path)), expected);
}

#[test]
fn nothing_is_touched_without_a_merge() {
    assert!(!MergedFile::touches(&[], &rp("a.txt")));
}

#[rstest]
#[case::no_merge(&[], &[("a.txt", Changed, FILE)], None)]
#[case::nothing_pending(&["a.txt"], &[], None)]
#[case::a_change_to_a_merged_file(&["a.txt"], &[("a.txt", Changed, FILE)], Some("a.txt"))]
#[case::a_delete_of_a_merged_file(&["a.txt"], &[("a.txt", Delete, FILE)], Some("a.txt"))]
#[case::a_rename_onto_a_merged_path(&["a.txt"], &[("a.txt", Renamed, FILE)], Some("a.txt"))]
#[case::an_add_in_a_merged_folder(&["n"], &[("n/y", Add, FILE)], Some("n/y"))]
#[case::a_change_deep_in_a_merged_folder(&["n"], &[("n/m/y", Changed, FILE)], Some("n/m/y"))]
#[case::a_deleted_folder_with_a_merged_file_in_it(&["n/x"], &[("n", Delete, DIR)], Some("n"))]
#[case::an_added_folder_with_a_merged_file_in_it(&["n/x"], &[("n", Add, DIR)], Some("n"))]
#[case::a_renamed_folder_with_a_merged_file_in_it(&["n/x"], &[("n", Renamed, DIR)], Some("n"))]
// A folder's own change has nothing in it to lose
#[case::not_a_folder_change_at_a_merged_folder(&["n"], &[("n", Changed, DIR)], None)]
#[case::not_a_folder_change_above_a_merged_file(&["n/x"], &[("n", Changed, DIR)], None)]
#[case::not_a_folder_change_in_a_merged_folder(&["n"], &[("n/m", Changed, DIR)], None)]
#[case::not_beside_a_merged_file(&["n/x"], &[("n/y", Changed, FILE)], None)]
#[case::not_a_name_starting_like_a_merged_one(&["n"], &[("n2", Changed, FILE), ("n2/y", Add, FILE)], None)]
#[case::not_a_folder_starting_like_a_merged_one(&["n2"], &[("n", Delete, DIR)], None)]
#[case::not_a_name_starting_like_a_merged_folder_and_a_backslash(&["n"], &[("n\\y", Changed, FILE)], None)]
#[case::the_first_in_order(&["a.txt", "n"], &[("b.txt", Changed, FILE), ("n/y", Add, FILE), ("a.txt", Changed, FILE)], Some("n/y"))]
#[case::the_first_that_counts(&["n"], &[("n", Changed, DIR), ("n/y", Add, FILE)], Some("n/y"))]
fn find_changed_since(#[case] merged_paths: &[&str], #[case] pending_entries: &[(&str, Pending, bool)], #[case] expected: Option<&str>) {
    let merged_files = merged_paths.iter().map(|&path| merged_file(path, Merged::Changed, FILE)).collect::<Vec<_>>();
    let pending_files = pending(pending_entries);
    let found = MergedFile::find_changed_since(&merged_files, &pending_files);
    assert_eq!(found.map(|pending_file| pending_file.path.to_slash()).as_deref(), expected);
    if let Some(found) = found {
        assert!(std::ptr::eq(found, pending_files.iter().find(|pending_file| pending_file.path == found.path).unwrap()), "it's the one in the list");
    }
}

#[test]
fn file_id_is_the_file_id_of_each_type() {
    let file_id = merged_id("a");
    for is_dir in [FILE, DIR] {
        for kind in [Merged::Add, Merged::Changed, Merged::Delete] {
            assert_eq!(merged_file_type("a", kind, is_dir).file_id(), file_id);
        }
    }
}

#[rstest]
#[case::an_added_file(Merged::Add, FILE, Some(FileEntry::File(vec![BlobId::new(b"a")])))]
#[case::an_added_folder(Merged::Add, DIR, Some(FileEntry::Directory))]
#[case::a_changed_file(Merged::Changed, FILE, Some(FileEntry::File(vec![BlobId::new(b"a")])))]
#[case::a_changed_folder(Merged::Changed, DIR, Some(FileEntry::Directory))]
#[case::a_deleted_file(Merged::Delete, FILE, None)]
#[case::a_deleted_folder(Merged::Delete, DIR, None)]
fn an_add_or_a_change_has_what_it_wrote_and_a_delete_nothing(#[case] kind: Merged, #[case] is_dir: bool, #[case] expected: Option<FileEntry>) {
    let merged_file = merged_file("a", kind, is_dir);
    assert_eq!(merged_file.entry(), expected.as_ref());
    assert_eq!(merged_file.merged_file_type.entry(), expected.as_ref());
    assert_eq!(merged_file.is_dir(), is_dir);
    assert_eq!(merged_file.merged_file_type.is_dir(), is_dir);
}

#[rstest]
#[case::an_add(Merged::Add, PendingFileType::Add)]
#[case::a_change(Merged::Changed, PendingFileType::Changed { changed_file_id: merged_id("a") })]
#[case::a_delete(Merged::Delete, PendingFileType::Delete { delete_file_id: merged_id("a") })]
fn pending_file_type_of_a_merged_file(#[case] kind: Merged, #[case] expected: PendingFileType) {
    for is_dir in [FILE, DIR] {
        assert_eq!(merged_file("a", kind, is_dir).pending_file_type(), expected);
    }
}

#[rstest]
#[case::a_changed_folder(Changed, DIR, true)]
#[case::a_changed_file(Changed, FILE, false)]
#[case::an_added_folder(Add, DIR, false)]
#[case::a_renamed_folder(Renamed, DIR, false)]
#[case::a_renamed_and_changed_folder(RenamedAndChanged, DIR, false)]
#[case::a_deleted_folder(Delete, DIR, false)]
#[case::an_added_file(Add, FILE, false)]
#[case::a_deleted_file(Delete, FILE, false)]
fn is_folder_change_only_for_a_changed_folder(#[case] kind: Pending, #[case] is_dir: bool, #[case] expected: bool) {
    assert_eq!(is_folder_change(&pending_file("a", kind, is_dir, true)), expected);
}

mod flatten {
    use super::*;

    /// What a pending change at a merged path becomes
    #[derive(Debug)]
    enum Becomes {
        /// The pending change as it was
        Kept,
        /// Nothing: added by the merge and deleted since, so the commit never had it
        Gone,
        AnAdd,
        /// A change of the file the merge changed or deleted, by its file ID
        AChange,
        /// A delete of the file the merge changed or deleted, by its file ID
        ADelete,
    }
    use Becomes::*;

    #[rstest]
    #[case::added_then_added(Merged::Add, Add, AnAdd)]
    #[case::added_then_changed(Merged::Add, Changed, AnAdd)]
    #[case::added_then_renamed(Merged::Add, Renamed, Kept)]
    #[case::added_then_renamed_and_changed(Merged::Add, RenamedAndChanged, Kept)]
    #[case::added_then_deleted(Merged::Add, Delete, Gone)]
    #[case::changed_then_added(Merged::Changed, Add, AChange)]
    #[case::changed_then_changed(Merged::Changed, Changed, AChange)]
    #[case::changed_then_renamed(Merged::Changed, Renamed, Kept)]
    #[case::changed_then_renamed_and_changed(Merged::Changed, RenamedAndChanged, Kept)]
    #[case::changed_then_deleted(Merged::Changed, Delete, ADelete)]
    #[case::deleted_then_added(Merged::Delete, Add, AChange)]
    #[case::deleted_then_changed(Merged::Delete, Changed, AChange)]
    #[case::deleted_then_renamed(Merged::Delete, Renamed, Kept)]
    #[case::deleted_then_renamed_and_changed(Merged::Delete, RenamedAndChanged, Kept)]
    #[case::deleted_then_deleted(Merged::Delete, Delete, ADelete)]
    fn a_pending_change_at_a_merged_path(#[case] merged_kind: Merged, #[case] pending_kind: Pending, #[case] becomes: Becomes) {
        // The merged file differs from the pending one in every field the result could take from it
        let merged_files = vec![merged_file("p", merged_kind, DIR)];
        let before = pending_file("p", pending_kind, FILE, false);
        let flattened = PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, std::slice::from_ref(&before));

        let expected_type = match becomes {
            Kept => before.pending_file_type.clone(),
            Gone => {
                assert_eq!(flattened, []);
                return;
            },
            AnAdd => PendingFileType::Add,
            AChange => PendingFileType::Changed { changed_file_id: merged_id("p") },
            ADelete => PendingFileType::Delete { delete_file_id: merged_id("p") },
        };
        assert_eq!(flattened, [PendingFile { pending_file_type: expected_type, ..before }], "only the type changes");
    }

    #[test]
    fn no_merge_leaves_the_pending_files() {
        let pending_files = vec![pending_file("a.txt", Changed, FILE, true), pending_file("n", Add, DIR, false), pending_file("d", Delete, DIR, true)];
        assert_eq!(PendingFile::flatten(TEST_WORKSPACE_ID, &[], &pending_files), pending_files);
        assert_eq!(PendingFile::flatten(TEST_WORKSPACE_ID, &[], &[]), []);
    }

    #[rstest]
    #[case::an_added_file(Merged::Add, FILE)]
    #[case::an_added_folder(Merged::Add, DIR)]
    #[case::a_changed_file(Merged::Changed, FILE)]
    #[case::a_changed_folder(Merged::Changed, DIR)]
    #[case::a_deleted_file(Merged::Delete, FILE)]
    #[case::a_deleted_folder(Merged::Delete, DIR)]
    fn a_merged_file_with_nothing_pending_becomes_a_marked_pending_change(#[case] kind: Merged, #[case] is_dir: bool) {
        let merged_files = vec![merged_file("p", kind, is_dir)];
        assert_eq!(PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &[]), [PendingFile {
            path: rp("p"),
            pending_file_type: merged_files[0].pending_file_type(),
            is_dir,
            to_be_committed: true,
            workspace_id: TEST_WORKSPACE_ID,
            workspace: Default::default(),
        }]);
    }

    #[test]
    fn unmerged_pending_files_are_kept_as_they_are() {
        let merged_files = a_merge();
        let unmerged = vec![
            pending_file("b.txt", Changed, FILE, false),
            pending_file("n/y", Add, FILE, true),
            pending_file("e", Renamed, DIR, false),
            pending_file("d2", Delete, DIR, true),
        ];
        let flattened = PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &unmerged);
        for pending_file in &unmerged {
            assert!(flattened.contains(pending_file), "{} is kept as it was", pending_file.path);
        }
        assert_eq!(flattened.len(), unmerged.len() + merged_files.len());
    }

    // Made again after the merge deleted it: the folder is back as committed, so it's in neither, and what it held is
    // merged as deleted on its own, so a new path in it is pending as it was
    #[test]
    fn a_folder_the_merge_deleted_made_again() {
        let merged_files = merged(&[("d", Merged::Delete, DIR), ("d/x", Merged::Delete, FILE)]);
        let pending_files = vec![pending_file("d", Add, DIR, true), pending_file("d/y", Add, FILE, true)];
        assert_eq!(sorted_by_path(PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &pending_files)), [
            PendingFile { pending_file_type: PendingFileType::Delete { delete_file_id: merged_id("d/x") }, ..pending_file("d/x", Delete, FILE, true) },
            pending_files[1].clone(),
        ]);
    }

    // Only a folder made again as a folder: a file where the merge deleted a folder, or a folder where it deleted a file,
    // is a change of what it deleted
    #[rstest]
    #[case::a_file_where_a_folder_was(DIR, FILE)]
    #[case::a_folder_where_a_file_was(FILE, DIR)]
    #[case::a_file_where_a_file_was(FILE, FILE)]
    fn a_deleted_path_made_again_as_something_else(#[case] deleted_is_dir: bool, #[case] is_dir: bool) {
        let merged_files = merged(&[("d", Merged::Delete, deleted_is_dir)]);
        let pending_files = vec![pending_file("d", Add, is_dir, true)];
        assert_eq!(PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &pending_files), [
            PendingFile { pending_file_type: PendingFileType::Changed { changed_file_id: merged_id("d") }, ..pending_files[0].clone() },
        ]);
    }

    #[test]
    fn merged_files_in_a_pending_deleted_folder_are_deleted_with_it() {
        let merged_files = merged(&[("a/x", Merged::Changed, FILE), ("a/m/y", Merged::Add, FILE), ("a/m/z", Merged::Delete, FILE), ("a2/x", Merged::Changed, FILE), ("b/x", Merged::Changed, FILE)]);
        let pending_files = vec![pending_file("a", Delete, DIR, true), pending_file("b", Renamed, DIR, true)];
        let flattened = sorted_by_path(PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &pending_files));
        let lines = flattened.iter().map(|pending_file| format!("{}: {:?}", pending_file.path, pending_file.pending_file_type)).collect::<Vec<_>>();
        // What the merge added goes; what the workspace had is deleted. A pending rename of the folder doesn't change
        // them, nor does a delete of a folder whose name starts the same.
        assert_eq!(lines, [
            format!("a: {:?}", pending_files[0].pending_file_type),
            format!("a/m/z: {:?}", PendingFileType::Delete { delete_file_id: merged_id("a/m/z") }),
            format!("a/x: {:?}", PendingFileType::Delete { delete_file_id: merged_id("a/x") }),
            format!("a2/x: {:?}", PendingFileType::Changed { changed_file_id: merged_id("a2/x") }),
            format!("b: {:?}", pending_files[1].pending_file_type),
            format!("b/x: {:?}", PendingFileType::Changed { changed_file_id: merged_id("b/x") }),
        ]);
    }

    #[test]
    fn a_merged_file_in_a_pending_deleted_folder_that_is_pending_itself_is_kept() {
        let merged_files = merged(&[("a/x", Merged::Changed, FILE)]);
        let pending_files = vec![pending_file("a", Delete, DIR, true), pending_file("a/x", Delete, FILE, true)];
        assert_eq!(sorted_by_path(PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &pending_files)), [
            pending_files[0].clone(),
            PendingFile { pending_file_type: PendingFileType::Delete { delete_file_id: merged_id("a/x") }, ..pending_files[1].clone() },
        ]);
    }

    // A folder the merge added, deleted since, leaves nothing: neither the folder nor what the merge put in it
    #[test]
    fn a_folder_the_merge_added_and_deleted_since_is_gone() {
        let merged_files = merged(&[("n", Merged::Add, DIR), ("n/x", Merged::Add, FILE), ("n/m", Merged::Add, DIR), ("n/m/y", Merged::Add, FILE)]);
        let pending_files = vec![pending_file("n", Delete, DIR, true), pending_file("n/x", Delete, FILE, true)];
        assert_eq!(PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &pending_files), []);
    }

    #[test]
    fn a_merged_file_and_a_pending_one_at_different_paths() {
        let merged_files = merged(&[("a.txt", Merged::Changed, FILE)]);
        let pending_files = vec![pending_file("b.txt", Changed, FILE, false)];
        assert_eq!(sorted_by_path(PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &pending_files)), [
            PendingFile { pending_file_type: PendingFileType::Changed { changed_file_id: merged_id("a.txt") }, ..pending_file("a.txt", Changed, FILE, true) },
            pending_files[0].clone(),
        ]);
    }

    fn merged_kind() -> impl Strategy<Value = Merged> {
        prop_oneof![Just(Merged::Add), Just(Merged::Changed), Just(Merged::Delete)]
    }

    fn pending_kind() -> impl Strategy<Value = Pending> {
        prop_oneof![Just(Add), Just(Changed), Just(Renamed), Just(RenamedAndChanged), Just(Delete)]
    }

    /// Any paths up to 3 deep. `a2` checks that a name that only starts with another one isn't taken for a folder it's in.
    fn path() -> impl Strategy<Value = String> {
        prop::collection::vec(prop::sample::select(&["a", "b", "a2"][..]), 1..=3).prop_map(|names| names.join("/"))
    }

    fn any_merged() -> impl Strategy<Value = Vec<MergedFile>> {
        prop::collection::btree_map(path(), (merged_kind(), any::<bool>()), 0..10)
            .prop_map(|entries: BTreeMap<String, (Merged, bool)>| entries.iter().map(|(path, &(kind, is_dir))| merged_file(path, kind, is_dir)).collect::<Vec<_>>())
            .prop_shuffle()
    }

    fn any_pending() -> impl Strategy<Value = Vec<PendingFile>> {
        prop::collection::btree_map(path(), (pending_kind(), any::<bool>(), any::<bool>()), 0..10)
            .prop_map(|entries: BTreeMap<String, (Pending, bool, bool)>| entries.iter().map(|(path, &(kind, is_dir, marked))| pending_file(path, kind, is_dir, marked)).collect::<Vec<_>>())
            .prop_shuffle()
    }

    proptest! {
        // The result is written back as pending files, keyed by path, so each path must come once
        #[test]
        fn each_path_comes_once_and_only_merged_ones_change(merged_files in any_merged(), pending_files in any_pending()) {
            let flattened = PendingFile::flatten(TEST_WORKSPACE_ID, &merged_files, &pending_files);

            let paths = flattened.iter().map(|pending_file| &pending_file.path).collect::<Vec<_>>();
            let unique = paths.iter().copied().collect::<HashSet<_>>();
            prop_assert_eq!(unique.len(), paths.len(), "a path came more than once: {:?}", paths);

            let merged_by_path = |path: &RepoPath| merged_files.iter().find(|merged_file| merged_file.path == *path);
            let pending_by_path = |path: &RepoPath| pending_files.iter().find(|pending_file| pending_file.path == *path);
            let pending_deleted = pending_files.iter()
                .filter(|pending_file| matches!(pending_file.pending_file_type, PendingFileType::Delete { .. }))
                .map(|pending_file| &pending_file.path)
                .collect::<Vec<_>>();

            let in_deleted_folder = |merged_file: &MergedFile| pending_deleted.iter().any(|folder| merged_file.path.is_under(folder));
            // Each pending path stays, unless the merge added it and it's been deleted since, or deleted a folder that's
            // been made again
            let mut expected = pending_files.iter()
                .filter(|pending_file| !merged_by_path(&pending_file.path).is_some_and(|merged_file| match (&merged_file.merged_file_type, &pending_file.pending_file_type) {
                    (MergedFileType::Add { .. }, PendingFileType::Delete { .. }) => true,
                    (MergedFileType::Delete { .. }, PendingFileType::Add) => merged_file.is_dir() && pending_file.is_dir,
                    _ => false,
                }))
                .map(|pending_file| &pending_file.path)
                .collect::<HashSet<_>>();
            // And each merged path joins them, unless the merge added it in a folder deleted since
            expected.extend(merged_files.iter()
                .filter(|merged_file| pending_by_path(&merged_file.path).is_none()
                    && !(in_deleted_folder(merged_file) && matches!(merged_file.merged_file_type, MergedFileType::Add { .. })))
                .map(|merged_file| &merged_file.path));
            prop_assert_eq!(unique, expected);

            for pending_file in &flattened {
                match (merged_by_path(&pending_file.path), pending_by_path(&pending_file.path)) {
                    // Only the type of a pending change can change, and only at a merged path
                    (None, Some(before)) => prop_assert_eq!(pending_file, before),
                    (Some(_), Some(before)) => prop_assert_eq!(pending_file, &PendingFile { pending_file_type: pending_file.pending_file_type.clone(), ..before.clone() }),
                    (Some(merged_file), None) => {
                        // Deleted with a folder deleted since
                        let pending_file_type = match in_deleted_folder(merged_file) {
                            true => PendingFileType::Delete { delete_file_id: merged_file.merged_file_type.file_id() },
                            false => merged_file.pending_file_type(),
                        };
                        prop_assert_eq!(&pending_file.pending_file_type, &pending_file_type);
                        prop_assert_eq!(pending_file.is_dir, merged_file.is_dir());
                        prop_assert!(pending_file.to_be_committed);
                    },
                    (None, None) => prop_assert!(false, "{} came from nowhere", pending_file.path),
                }
            }
        }
    }
}

mod active_merge {
    use super::*;

    fn conflict(path: &str) -> MergeConflict {
        MergeConflict { path: rp(path), from: hash_id("from"), ancestor: Some(hash_id("ancestor")), to: hash_id("to"), resolution: None, kind: ConflictKind::Contents }
    }

    fn resolved(path: &str) -> MergedFile {
        MergedFile {
            resolution: Some(ConflictResolution::KeepIncoming),
            pre_merge: Some(PreMergeFile { pending_file_type: pending_file_type(path, Changed), is_dir: FILE, to_be_committed: false, entry: None }),
            ..merged_file(path, Merged::Changed, FILE)
        }
    }

    fn resolving(from_commit_id: CommitId, merged_files: Vec<MergedFile>) -> ActiveMerge {
        ActiveMerge::ResolvingMerge {
            from_commit_id,
            conflicts: toasty::Json(vec![conflict("c.txt")]),
            clean_files: toasty::Json(vec![MergeFile { path: rp("clean.txt"), merge_file_type: MergeFileType::Add { added_file_id: hash_id("clean") }, is_dir: FILE }]),
            merged_files: toasty::Json(merged_files),
        }
    }

    fn ready(from_commit_id: CommitId, merged_files: Vec<MergedFile>) -> ActiveMerge {
        ActiveMerge::MergeReady { from_commit_id, merged_files: toasty::Json(merged_files) }
    }

    fn workspace(active_merge: Option<ActiveMerge>) -> Result<Workspace, anyhow::Error> {
        Ok(Workspace {
            workspace_id: TEST_WORKSPACE_ID,
            name: "workspace".to_string(),
            user_id: UserId(Uuid::nil()),
            server_url: ServerUrl::try_new("127.0.0.1:1")?,
            working_parent: Parent::default(),
            active_merge: toasty::Json(active_merge),
            files_matched_at: jiff::Timestamp::UNIX_EPOCH,
            pending_files: Default::default(),
        })
    }

    #[test]
    fn while_resolving_conflicts() {
        let merged_files = vec![resolved("a.txt"), merged_file("b", Merged::Add, DIR)];
        let active_merge = resolving(CommitId(7), merged_files.clone());
        assert_eq!(active_merge.from_commit_id(), &CommitId(7));
        assert_eq!(active_merge.merged_files(), merged_files);
    }

    #[test]
    fn once_ready() {
        let merged_files = vec![resolved("a.txt"), merged_file("c.txt", Merged::Changed, FILE), merged_file("d", Merged::Delete, DIR)];
        let active_merge = ready(CommitId(9), merged_files.clone());
        assert_eq!(active_merge.from_commit_id(), &CommitId(9));
        assert_eq!(active_merge.merged_files(), merged_files);
    }

    #[test]
    fn with_nothing_merged_yet() {
        assert_eq!(resolving(CommitId(1), vec![]).merged_files(), []);
        assert_eq!(ready(CommitId(1), vec![]).merged_files(), []);
    }

    #[test]
    fn a_workspace_without_a_merge_has_no_merged_files() -> Result<(), anyhow::Error> {
        assert_eq!(workspace(None)?.merged_files(), []);
        Ok(())
    }

    #[test]
    fn a_workspace_has_its_merges_files() -> Result<(), anyhow::Error> {
        let merged_files = vec![resolved("a.txt"), merged_file("n", Merged::Add, DIR)];
        assert_eq!(workspace(Some(resolving(CommitId(2), merged_files.clone())))?.merged_files(), merged_files);
        assert_eq!(workspace(Some(ready(CommitId(3), merged_files.clone())))?.merged_files(), merged_files);
        Ok(())
    }
}
