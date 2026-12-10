//! Which pending files a commit or an undo takes, starting from the ones marked to be committed, and the pending
//! renames. `PendingFile::select_for_commit` pulls in the added and renamed folders a marked item is in, and leaves out
//! a marked folder delete while something under it isn't taken. `PendingFile::select_for_undo` pulls in the deleted
//! folders a marked item is in, and the folders replaced by a file, and gives back the paths of everything else.

use std::collections::{BTreeMap, HashMap, HashSet};

use common::{
    db::file::FileId,
    workspace::{
        manytomany::pendingfile::{PendingFile, PendingFileType},
        workspace::WorkspaceId,
    },
};
use proptest::prelude::*;
use rstest::rstest;
use uuid::Uuid;

#[derive(Debug, Clone, Copy)]
enum Kind {
    Add,
    Changed,
    /// A folder replaced by a file: changed, and not a folder, though what was in it is pending
    ChangedToAFile,
    Renamed,
    RenamedAndChanged,
    Delete,
}
use Kind::*;

const MARKED: bool = true;
const UNMARKED: bool = false;

/// A file ID made from the path, so different paths get different IDs
fn file_id(path: &str) -> FileId {
    // FNV-1a
    let id = path.bytes().fold(0x6c62272e07bb014262b821756295c58d_u128, |hash, byte| (hash ^ byte as u128).wrapping_mul(0x0000000001000000000000000000013B));
    FileId(Uuid::from_u128(id))
}

fn pending_file_type(path: &str, kind: Kind) -> PendingFileType {
    match kind {
        Add => PendingFileType::Add,
        Changed | ChangedToAFile => PendingFileType::Changed { changed_file_id: file_id(path) },
        Renamed => PendingFileType::Renamed { renamed_file_id: file_id(path) },
        RenamedAndChanged => PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id(path) },
        Delete => PendingFileType::Delete { delete_file_id: file_id(path) },
    }
}

/// The pending files, as rows. A path with another one under it is a folder, unless it's `ChangedToAFile`.
fn pending(entries: &[(&str, Kind, bool)]) -> Vec<PendingFile> {
    entries.iter().map(|&(path, kind, to_be_committed)| PendingFile {
        path: path.to_string(),
        pending_file_type: pending_file_type(path, kind),
        is_dir: !matches!(kind, ChangedToAFile) && entries.iter().any(|(other, ..)| other.strip_prefix(path).is_some_and(|rest| rest.starts_with('/'))),
        to_be_committed,
        workspace_id: WorkspaceId::default(),
        workspace: Default::default(),
    }).collect()
}

fn sorted_paths<'a>(paths: impl IntoIterator<Item = &'a String>) -> Vec<&'a str> {
    let mut paths = paths.into_iter().map(String::as_str).collect::<Vec<_>>();
    paths.sort();
    paths
}

fn paths(pending_files: &[PendingFile]) -> Vec<&str> {
    sorted_paths(pending_files.iter().map(|pending_file| &pending_file.path))
}

/// The input's items whose paths are in `paths`, in the input's order and unchanged
fn subset(pending_files: &[PendingFile], selected: &[PendingFile]) -> Vec<PendingFile> {
    let selected_paths = selected.iter().map(|pending_file| pending_file.path.as_str()).collect::<HashSet<_>>();
    pending_files.iter().filter(|pending_file| selected_paths.contains(pending_file.path.as_str())).cloned().collect()
}

fn is_under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.starts_with('/'))
}

#[rstest]
#[case::nothing_pending(&[], &[])]
#[case::nothing_marked(&[("a.txt", Changed, UNMARKED), ("b", Add, UNMARKED)], &[])]
// Each kind of change, when marked
#[case::an_add(&[("a.txt", Add, MARKED)], &["a.txt"])]
#[case::a_change(&[("a.txt", Changed, MARKED)], &["a.txt"])]
#[case::a_rename(&[("a.txt", Renamed, MARKED)], &["a.txt"])]
#[case::a_rename_and_change(&[("a.txt", RenamedAndChanged, MARKED)], &["a.txt"])]
#[case::a_file_delete(&[("a.txt", Delete, MARKED)], &["a.txt"])]
#[case::only_the_marked_ones(&[("a.txt", Changed, MARKED), ("b.txt", Changed, UNMARKED), ("c.txt", Delete, UNMARKED)], &["a.txt"])]
// The added and renamed folders a marked item is in go in too
#[case::an_added_folder(&[("n", Add, UNMARKED), ("n/x", Add, MARKED)], &["n", "n/x"])]
#[case::nested_added_folders(&[("n", Add, UNMARKED), ("n/m", Add, UNMARKED), ("n/m/x", Add, MARKED)], &["n", "n/m", "n/m/x"])]
#[case::a_renamed_folder(&[("b", Renamed, UNMARKED), ("b/x", Changed, MARKED)], &["b", "b/x"])]
#[case::a_renamed_and_changed_folder(&[("b", RenamedAndChanged, UNMARKED), ("b/x", Changed, MARKED)], &["b", "b/x"])]
#[case::a_renamed_folder_further_up(&[("b", Renamed, UNMARKED), ("b/m/x", Changed, MARKED)], &["b", "b/m/x"])]
#[case::a_renamed_folder_above_an_added_one(&[("b", Renamed, UNMARKED), ("b/n", Add, UNMARKED), ("b/n/x", Add, MARKED)], &["b", "b/n", "b/n/x"])]
#[case::a_renamed_folder_above_a_marked_delete(&[("b", Renamed, UNMARKED), ("b/x", Delete, MARKED)], &["b", "b/x"])]
#[case::not_the_siblings(&[("n", Add, UNMARKED), ("n/x", Add, MARKED), ("n/y", Add, UNMARKED)], &["n", "n/x"])]
#[case::not_a_changed_folder(&[("a", Changed, UNMARKED), ("a/x", Changed, MARKED)], &["a/x"])]
#[case::not_a_deleted_folder(&[("a", Delete, UNMARKED), ("a/x", Delete, MARKED)], &["a/x"])]
#[case::not_a_folder_with_a_longer_name(&[("n", Add, UNMARKED), ("n2/x", Add, MARKED)], &["n2/x"])]
// An added or renamed folder goes in without what's under it
#[case::an_added_folder_without_its_files(&[("n", Add, MARKED), ("n/x", Add, UNMARKED)], &["n"])]
#[case::a_renamed_folder_without_its_changes(&[("b", Renamed, MARKED), ("b/x", Changed, UNMARKED), ("b/y", Delete, UNMARKED)], &["b"])]
// A marked folder delete stays out while anything under it isn't taken
#[case::a_folder_delete_with_everything_under_it(&[("a", Delete, MARKED), ("a/x", Delete, MARKED), ("a/y", Delete, MARKED)], &["a", "a/x", "a/y"])]
#[case::a_folder_delete_with_an_unmarked_file(&[("a", Delete, MARKED), ("a/x", Delete, MARKED), ("a/y", Delete, UNMARKED)], &["a/x"])]
#[case::a_folder_delete_with_an_unmarked_deep_file(&[("a", Delete, MARKED), ("a/b", Delete, MARKED), ("a/b/c", Delete, UNMARKED)], &[])]
#[case::a_folder_delete_with_an_unmarked_sibling(&[("a", Delete, MARKED), ("b", Delete, UNMARKED)], &["a"])]
#[case::a_folder_delete_with_an_unmarked_longer_name(&[("a", Delete, MARKED), ("a2/x", Delete, UNMARKED)], &["a"])]
#[case::a_folder_delete_with_a_pulled_in_folder_under_it(&[("a", Delete, MARKED), ("a/n", Add, UNMARKED), ("a/n/x", Add, MARKED)], &["a", "a/n", "a/n/x"])]
// A folder that a marked item pulls in stays out when that item does: the commit would otherwise hold a change nobody
// marked, and nothing that was
#[case::a_renamed_folder_above_a_folder_delete_that_stays_out(&[("b", Renamed, UNMARKED), ("b/x", Delete, MARKED), ("b/x/y", Delete, UNMARKED)], &[])]
#[case::a_renamed_folder_still_needed_by_another_item(&[("b", Renamed, UNMARKED), ("b/x", Delete, MARKED), ("b/x/y", Delete, UNMARKED), ("b/z", Changed, MARKED)], &["b", "b/z"])]
fn select_for_commit(#[case] entries: &[(&str, Kind, bool)], #[case] expected: &[&str]) {
    let pending_files = pending(entries);
    let selected = PendingFile::select_for_commit(&pending_files);
    assert_eq!(paths(&selected), expected);
    assert_eq!(selected, subset(&pending_files, &selected), "the selected items are the input's, unchanged and in order");
}

#[rstest]
#[case::nothing_pending(&[], &[], &[])]
#[case::nothing_marked(&[("a.txt", Changed, UNMARKED), ("b", Delete, UNMARKED)], &[], &["a.txt", "b"])]
// Each kind of change, when marked
#[case::an_add(&[("a.txt", Add, MARKED)], &["a.txt"], &[])]
#[case::a_change(&[("a.txt", Changed, MARKED)], &["a.txt"], &[])]
#[case::a_rename(&[("a.txt", Renamed, MARKED)], &["a.txt"], &[])]
#[case::a_rename_and_change(&[("a.txt", RenamedAndChanged, MARKED)], &["a.txt"], &[])]
#[case::a_delete(&[("a.txt", Delete, MARKED)], &["a.txt"], &[])]
#[case::only_the_marked_ones(&[("a.txt", Changed, MARKED), ("b.txt", Add, UNMARKED), ("c.txt", Delete, UNMARKED)], &["a.txt"], &["b.txt", "c.txt"])]
// The deleted folders a marked item is in go in too, without their other contents
#[case::a_deleted_folder(&[("a", Delete, UNMARKED), ("a/x", Delete, MARKED), ("a/y", Delete, UNMARKED)], &["a", "a/x"], &["a/y"])]
#[case::nested_deleted_folders(&[("a", Delete, UNMARKED), ("a/b", Delete, UNMARKED), ("a/b/c", Delete, MARKED)], &["a", "a/b", "a/b/c"], &[])]
#[case::a_deleted_folder_further_up(&[("a", Delete, UNMARKED), ("a/b/c", Delete, MARKED)], &["a", "a/b/c"], &[])]
#[case::not_an_added_folder(&[("n", Add, UNMARKED), ("n/x", Add, MARKED)], &["n/x"], &["n"])]
#[case::not_a_changed_folder(&[("a", Changed, UNMARKED), ("a/x", Changed, MARKED)], &["a/x"], &["a"])]
// The folders a marked item is in that a file replaced go in too, as it can't be put back in a file
#[case::a_folder_replaced_by_a_file(&[("a", ChangedToAFile, UNMARKED), ("a/x", Delete, MARKED), ("a/y", Delete, UNMARKED)], &["a", "a/x"], &["a/y"])]
#[case::a_folder_replaced_by_a_file_further_up(&[("a", ChangedToAFile, UNMARKED), ("a/b", Delete, UNMARKED), ("a/b/c", Delete, MARKED)], &["a", "a/b", "a/b/c"], &[])]
#[case::a_marked_folder_replaced_by_a_file(&[("a", ChangedToAFile, MARKED), ("a/x", Delete, UNMARKED)], &["a"], &["a/x"])]
#[case::not_a_renamed_folder(&[("b", Renamed, UNMARKED), ("b/x", Changed, MARKED)], &["b/x"], &["b"])]
#[case::not_a_renamed_and_changed_folder(&[("b", RenamedAndChanged, UNMARKED), ("b/x", Changed, MARKED)], &["b/x"], &["b"])]
#[case::not_a_folder_with_a_longer_name(&[("a", Delete, UNMARKED), ("a2/x", Delete, MARKED)], &["a2/x"], &["a"])]
// A marked folder doesn't take what's under it
#[case::a_marked_deleted_folder(&[("a", Delete, MARKED), ("a/x", Delete, UNMARKED)], &["a"], &["a/x"])]
#[case::a_marked_added_folder(&[("n", Add, MARKED), ("n/x", Add, UNMARKED)], &["n"], &["n/x"])]
fn select_for_undo(#[case] entries: &[(&str, Kind, bool)], #[case] expected_undone: &[&str], #[case] expected_kept: &[&str]) {
    let pending_files = pending(entries);
    let (undone, kept) = PendingFile::select_for_undo(pending_files.clone());
    assert_eq!(paths(&undone), expected_undone);
    assert_eq!(sorted_paths(&kept), expected_kept);
    assert_eq!(undone, subset(&pending_files, &undone), "the undone items are the input's, unchanged and in order");
}

#[test]
fn renames_are_the_renamed_paths_with_their_file_ids() {
    let pending_files = pending(&[
        ("added", Add, MARKED),
        ("changed", Changed, MARKED),
        ("renamed", Renamed, UNMARKED),
        ("renamed/inner", Renamed, MARKED),
        ("renamed_and_changed", RenamedAndChanged, MARKED),
        ("deleted", Delete, MARKED),
    ]);
    assert_eq!(PendingFile::renames(&pending_files), HashMap::from([
        ("renamed".to_string(), file_id("renamed")),
        ("renamed/inner".to_string(), file_id("renamed/inner")),
        ("renamed_and_changed".to_string(), file_id("renamed_and_changed")),
    ]));
}

#[test]
fn no_renames() {
    assert_eq!(PendingFile::renames(&[]), HashMap::new());
    assert_eq!(PendingFile::renames(&pending(&[("a", Add, MARKED), ("b", Changed, MARKED), ("c", Delete, MARKED)])), HashMap::new());
}

fn kind() -> impl Strategy<Value = Kind> {
    prop_oneof![Just(Add), Just(Changed), Just(ChangedToAFile), Just(Renamed), Just(RenamedAndChanged), Just(Delete)]
}

/// Any set of pending paths up to 4 deep, with any kinds and marks. `a2` checks that a name that only starts with
/// another one isn't taken for a folder it's in.
fn any_pending() -> impl Strategy<Value = Vec<PendingFile>> {
    let path = prop::collection::vec(prop::sample::select(&["a", "b", "a2"][..]), 1..=4).prop_map(|names| names.join("/"));
    prop::collection::btree_map(path, (kind(), any::<bool>()), 0..24).prop_map(|entries: BTreeMap<String, (Kind, bool)>| {
        let entries = entries.iter().map(|(path, &(kind, marked))| (path.as_str(), kind, marked)).collect::<Vec<_>>();
        pending(&entries)
    }).prop_shuffle()
}

fn is_added_or_renamed(pending_file: &PendingFile) -> bool {
    matches!(pending_file.pending_file_type, PendingFileType::Add | PendingFileType::Renamed { .. } | PendingFileType::RenamedAndChanged { .. })
}

fn is_delete(pending_file: &PendingFile) -> bool {
    matches!(pending_file.pending_file_type, PendingFileType::Delete { .. })
}

/// A folder replaced by a file
fn is_changed_to_a_file(pending_file: &PendingFile) -> bool {
    matches!(pending_file.pending_file_type, PendingFileType::Changed { .. }) && !pending_file.is_dir
}

proptest! {
    #[test]
    fn select_for_commit_properties(pending_files in any_pending()) {
        let selected = PendingFile::select_for_commit(&pending_files);
        let selected_paths = selected.iter().map(|pending_file| pending_file.path.as_str()).collect::<HashSet<_>>();

        prop_assert_eq!(&selected, &subset(&pending_files, &selected), "the selected items are the input's, unchanged and in order");

        for pending_file in &pending_files {
            let path = pending_file.path.as_str();
            let is_selected = selected_paths.contains(path);
            if pending_file.to_be_committed && !is_delete(pending_file) {
                prop_assert!(is_selected, "a marked {path} that isn't a delete is selected");
            }
            if pending_file.to_be_committed && is_delete(pending_file) {
                let all_under_selected = pending_files.iter().filter(|other| is_under(&other.path, path)).all(|other| selected_paths.contains(other.path.as_str()));
                prop_assert_eq!(is_selected, all_under_selected, "a marked delete of {} is selected exactly when everything under it is", path);
            }
            if !pending_file.to_be_committed && is_selected {
                prop_assert!(is_added_or_renamed(pending_file), "an unmarked {path} is only selected when it's an added or renamed folder");
                prop_assert!(selected.iter().any(|other| other.to_be_committed && is_under(&other.path, path)), "an unmarked {path} is only selected for a marked item under it that is too");
            }
            if is_selected {
                for parent in pending_files.iter().filter(|parent| is_under(path, &parent.path) && is_added_or_renamed(parent)) {
                    prop_assert!(selected_paths.contains(parent.path.as_str()), "{path} is selected, so the added or renamed {} it's in is too", parent.path);
                }
            }
        }
    }

    #[test]
    fn select_for_undo_properties(pending_files in any_pending()) {
        let (undone, kept) = PendingFile::select_for_undo(pending_files.clone());
        let undone_paths = undone.iter().map(|pending_file| pending_file.path.clone()).collect::<HashSet<_>>();

        prop_assert_eq!(&undone, &subset(&pending_files, &undone), "the undone items are the input's, unchanged and in order");
        prop_assert!(undone_paths.is_disjoint(&kept), "nothing is both undone and kept");
        let all_paths = pending_files.iter().map(|pending_file| pending_file.path.clone()).collect::<HashSet<_>>();
        prop_assert_eq!(undone_paths.union(&kept).cloned().collect::<HashSet<_>>(), all_paths, "every path is undone or kept");

        for pending_file in &pending_files {
            let path = pending_file.path.as_str();
            let marked_under = pending_files.iter().any(|other| other.to_be_committed && is_under(&other.path, path));
            let expected = pending_file.to_be_committed || (is_delete(pending_file) || is_changed_to_a_file(pending_file)) && marked_under;
            prop_assert_eq!(undone_paths.contains(path), expected, "{} is undone exactly when it's marked, or a deleted folder or one a file replaced with a marked item under it", path);
        }
    }
}
