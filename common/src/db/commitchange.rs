use serde::{Deserialize, Serialize};

use crate::{db::{commit::CommitId, diff::{Rename, TreeChanges}}, paths::RepoPath};

// What a commit changed from its parent commit, worked out by the server when the commit is made. Only for showing and
// diffing a commit's changes. Anything that changes workspace files, like switching commits, merging or undoing, works
// from the commits' trees instead, since those are what was committed and these are only derived from them.
#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Model)]
#[key(commit_id, path)]
pub struct CommitChange {
    pub commit_id: CommitId,
    #[index]
    pub path: RepoPath,
    pub change_type: CommitChangeType,
    pub is_dir: bool,
    #[index]
    pub revision: u64,
}

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone, toasty::Embed)]
pub enum CommitChangeType {
    Added,
    Changed,
    Deleted,
    Renamed { renamed_from: RepoPath },
    RenamedAndChanged { renamed_and_changed_from: RepoPath },
}

impl CommitChange {
    #[must_use]
    pub fn from_tree_changes(commit_id: CommitId, revision: u64, changes: TreeChanges) -> Vec<CommitChange> {
        let TreeChanges { changed, added, deleted, renamed, renamed_and_changed, dir_paths } = changes;
        changed.into_iter().map(|path| (path, CommitChangeType::Changed))
            .chain(added.into_iter().map(|path| (path, CommitChangeType::Added)))
            .chain(deleted.into_iter().map(|path| (path, CommitChangeType::Deleted)))
            .chain(renamed.into_iter().map(|Rename { new_path, old_path }| (new_path, CommitChangeType::Renamed { renamed_from: old_path })))
            .chain(renamed_and_changed.into_iter().map(|Rename { new_path, old_path }| (new_path, CommitChangeType::RenamedAndChanged { renamed_and_changed_from: old_path })))
            .map(|(path, change_type)| CommitChange { commit_id, is_dir: dir_paths.contains(&path), path, change_type, revision })
            .collect()
    }

    #[must_use]
    pub fn to_tree_changes(commit_changes: Vec<CommitChange>) -> TreeChanges {
        let mut changes = TreeChanges::default();
        for commit_change in commit_changes {
            if commit_change.is_dir {
                changes.dir_paths.insert(commit_change.path.clone());
            }
            match commit_change.change_type {
                CommitChangeType::Added => changes.added.push(commit_change.path),
                CommitChangeType::Changed => changes.changed.push(commit_change.path),
                CommitChangeType::Deleted => changes.deleted.push(commit_change.path),
                CommitChangeType::Renamed { renamed_from } => changes.renamed.push(Rename { new_path: commit_change.path, old_path: renamed_from }),
                CommitChangeType::RenamedAndChanged { renamed_and_changed_from } => changes.renamed_and_changed.push(Rename { new_path: commit_change.path, old_path: renamed_and_changed_from }),
            }
        }
        changes.changed.sort();
        changes.added.sort();
        changes.deleted.sort();
        changes.renamed.sort();
        changes.renamed_and_changed.sort();
        changes
    }
}
