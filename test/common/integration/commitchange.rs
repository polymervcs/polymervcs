//! A commit's changes as the server stores them, one `CommitChange` row per path, and as the client reads them back
//! into a `TreeChanges`.

use std::{
    collections::HashSet,
    hash::{DefaultHasher, Hash, Hasher},
};

use common::{
    db::{
        commit::CommitId,
        commitchange::{CommitChange, CommitChangeType},
        diff::{Rename, TreeChanges},
    },
    paths::RepoPath,
    testing::rp,
};
use proptest::prelude::*;

fn rename(new_path: &str, old_path: &str) -> Rename {
    Rename { new_path: rp(new_path), old_path: rp(old_path) }
}

fn paths(paths: &[&str]) -> Vec<RepoPath> {
    paths.iter().map(|path| rp(path)).collect()
}

fn row(path: &str, change_type: CommitChangeType, is_dir: bool) -> CommitChange {
    CommitChange { commit_id: CommitId(7), path: rp(path), change_type, is_dir, revision: 3 }
}

/// The lists sorted, as `to_tree_changes` gives them
fn sorted(mut changes: TreeChanges) -> TreeChanges {
    changes.changed.sort();
    changes.added.sort();
    changes.deleted.sort();
    changes.renamed.sort();
    changes.renamed_and_changed.sort();
    changes
}

#[test]
fn each_change_becomes_one_row_and_comes_back() {
    let changes = TreeChanges {
        changed: paths(&["z.txt", "folder"]),
        added: paths(&["new", "new/a.txt"]),
        deleted: paths(&["gone.txt"]),
        renamed: vec![rename("moved", "was"), rename("b.txt", "a.txt")],
        renamed_and_changed: vec![rename("d.txt", "c.txt")],
        dir_paths: HashSet::from(["folder", "new", "moved"].map(rp)),
    };

    let mut rows = CommitChange::from_tree_changes(CommitId(7), 3, changes.clone());
    rows.sort_by(|a, b| a.path.cmp(&b.path));
    assert_eq!(rows, [
        row("b.txt", CommitChangeType::Renamed { renamed_from: rp("a.txt") }, false),
        row("d.txt", CommitChangeType::RenamedAndChanged { renamed_and_changed_from: rp("c.txt") }, false),
        row("folder", CommitChangeType::Changed, true),
        row("gone.txt", CommitChangeType::Deleted, false),
        // A renamed folder is a folder at its new path, the row's key
        row("moved", CommitChangeType::Renamed { renamed_from: rp("was") }, true),
        row("new", CommitChangeType::Added, true),
        row("new/a.txt", CommitChangeType::Added, false),
        row("z.txt", CommitChangeType::Changed, false),
    ]);

    assert_eq!(CommitChange::to_tree_changes(rows), sorted(changes));
}

#[test]
fn no_changes_give_no_rows() {
    assert_eq!(CommitChange::from_tree_changes(CommitId(7), 3, TreeChanges::default()), []);
    assert_eq!(CommitChange::to_tree_changes(vec![]), TreeChanges::default());
}

#[derive(Debug, Clone)]
enum Kind {
    Changed,
    Added,
    Deleted,
    Renamed(String),
    RenamedAndChanged(String),
}

// A small alphabet, so that paths sort against each other in interesting ways and an old path is often another
// entry's path, as when `a` is renamed to `b` and a new `a` added
const PATH: &str = "[ab/. é]{0,5}";

/// Changes as `find_changes` gives them: each path (the new path, for a rename) in one list at most, and `dir_paths`
/// only holding paths from the lists. The lists are in any order.
fn tree_changes() -> impl Strategy<Value = TreeChanges> {
    let kind = prop_oneof![
        Just(Kind::Changed),
        Just(Kind::Added),
        Just(Kind::Deleted),
        PATH.prop_map(Kind::Renamed),
        PATH.prop_map(Kind::RenamedAndChanged),
    ];
    prop::collection::btree_map(PATH, (kind, any::<bool>()), 0..24)
        .prop_flat_map(|entries| Just(entries.into_iter().collect::<Vec<_>>()).prop_shuffle())
        .prop_map(|entries| {
            let mut changes = TreeChanges::default();
            for (path, (kind, is_dir)) in entries {
                let path = rp(&path);
                if is_dir {
                    changes.dir_paths.insert(path.clone());
                }
                match kind {
                    Kind::Changed => changes.changed.push(path),
                    Kind::Added => changes.added.push(path),
                    Kind::Deleted => changes.deleted.push(path),
                    Kind::Renamed(old_path) => changes.renamed.push(Rename { new_path: path, old_path: rp(&old_path) }),
                    Kind::RenamedAndChanged(old_path) => changes.renamed_and_changed.push(Rename { new_path: path, old_path: rp(&old_path) }),
                }
            }
            changes
        })
}

fn len(changes: &TreeChanges) -> usize {
    changes.changed.len() + changes.added.len() + changes.deleted.len() + changes.renamed.len() + changes.renamed_and_changed.len()
}

proptest! {
    /// The client reads the rows back in whatever order the database gives, so they're put back in an order picked
    /// by `order` first.
    #[test]
    fn rows_turn_back_into_the_same_changes(changes in tree_changes(), commit_id: u64, revision: u64, order: u64) {
        let mut rows = CommitChange::from_tree_changes(CommitId(commit_id), revision, changes.clone());

        prop_assert_eq!(rows.len(), len(&changes));
        for row in &rows {
            prop_assert_eq!(row.commit_id, CommitId(commit_id));
            prop_assert_eq!(row.revision, revision);
            prop_assert_eq!(row.is_dir, changes.dir_paths.contains(&row.path), "is_dir of {:?}", row.path);
        }

        rows.sort_by_key(|row| {
            let mut hasher = DefaultHasher::new();
            (order, &row.path).hash(&mut hasher);
            hasher.finish()
        });
        prop_assert_eq!(CommitChange::to_tree_changes(rows), sorted(changes));
    }
}
