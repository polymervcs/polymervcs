use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{file::FileId, filepath::FilePath}, get_workspace, workspace::workspace::{Workspace, WorkspaceId}};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, toasty::Model)]
pub struct PendingFile {
    #[key]
    pub path: String,
    pub pending_file_type: PendingFileType,
    pub is_dir: bool,
    pub to_be_committed: bool,
    #[index]
    pub workspace_id: WorkspaceId,
    #[belongs_to(references = workspace_id)]
    pub workspace: toasty::Deferred<Workspace>,
}

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, toasty::Embed)]
pub enum PendingFileType {
    Add,
    Changed { changed_file_id: FileId },
    Renamed { renamed_file_id: FileId },
    RenamedAndChanged { renamed_and_changed_file_id: FileId },
    Delete { delete_file_id: FileId },
}

impl PendingFile {
    pub async fn get_descendants(db: &mut dyn toasty::Executor, file_path: &str) -> Result<Vec<PendingFile>, anyhow::Error> {
        Ok(get_workspace(db).await?
            .pending_files()
            .exec(db).await?
            .into_iter()
            // Only paths under file_path, not file_path itself or a sibling like "{file_path}2"
            .filter(|pending_file| pending_file.path.strip_prefix(file_path).is_some_and(|rest| rest.starts_with(['/', '\\'])))
            .collect::<Vec<_>>())
    }

    pub async fn has_any(db: &mut dyn toasty::Executor) -> Result<bool, anyhow::Error> {
        Ok(get_workspace(db).await?.pending_files().first().exec(db).await?.is_some())
    }

    // The folders `path` is in, innermost first, not including the workspace root
    pub fn parent_paths(path: &str) -> impl Iterator<Item = &str> {
        FilePath::parent_paths(path)
    }

    pub async fn renamed_from(db: &mut dyn toasty::Executor, path: &str, renamed_file_id: &FileId) -> Result<String, anyhow::Error> {
        let name_start = |path: &str| path.rfind(['/', '\\']).map_or(0, |i| i + 1);
        let old_path = FilePath::get_or_err(db, renamed_file_id).await?.path;
        Ok(format!("{}{}", &path[..name_start(path)], &old_path[name_start(&old_path)..]))
    }

    pub fn renames<'a>(pending_files: impl IntoIterator<Item = &'a PendingFile>) -> HashMap<String, FileId> {
        pending_files.into_iter().filter_map(|pending_file| match pending_file.pending_file_type {
            PendingFileType::Renamed { renamed_file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id } => Some((pending_file.path.clone(), renamed_file_id)),
            _ => None,
        }).collect()
    }

    pub async fn unrename(db: &mut dyn toasty::Executor, path: &str, renames: &HashMap<String, FileId>) -> Result<String, anyhow::Error> {
        let mut unrenamed_path = path.to_string();
        // Innermost first, so the part of the path before each one is still unchanged
        for renamed_path in std::iter::once(path).chain(Self::parent_paths(path)) {
            let Some(renamed_file_id) = renames.get(renamed_path) else { continue; };
            unrenamed_path = format!("{}{}", Self::renamed_from(db, renamed_path, renamed_file_id).await?, &unrenamed_path[renamed_path.len()..]);
        }
        Ok(unrenamed_path)
    }

    pub async fn committed_path(workspace_db: &mut dyn toasty::Executor, db: &mut dyn toasty::Executor, path: &str) -> Result<String, anyhow::Error> {
        let mut parents = vec![];
        for parent_path in Self::parent_paths(path) {
            parents.extend(PendingFile::filter_by_path(parent_path).first().exec(workspace_db).await?);
        }
        Self::unrename(db, path, &Self::renames(&parents)).await
    }

    // The pending files a commit takes, starting from the ones to be committed:
    // - A to-be-committed item's pending added/renamed folders go in too, since its path can't exist in the commit without them.
    // - A to-be-committed folder delete stays out while anything under it isn't taken, since committing it would delete those too.
    //   The folders only it pulled in then stay out as well, so the commit doesn't take changes that nothing to be committed needs.
    pub fn select_for_commit(pending_files: &[PendingFile]) -> Vec<PendingFile> {
        let by_path = pending_files.iter().map(|pending_file| (pending_file.path.as_str(), pending_file)).collect::<HashMap<_, _>>();

        let mut to_be_committed = pending_files.iter()
            .filter(|pending_file| pending_file.to_be_committed)
            .map(|pending_file| pending_file.path.as_str())
            .collect::<HashSet<_>>();
        // Leaving out a folder delete can leave out folders it pulled in, and so more folder deletes above them
        loop {
            let mut included = to_be_committed.clone();
            for &path in &to_be_committed {
                for parent_path in Self::parent_paths(path) {
                    if by_path.get(parent_path).is_some_and(|parent| matches!(parent.pending_file_type, PendingFileType::Add | PendingFileType::Renamed { .. } | PendingFileType::RenamedAndChanged { .. })) {
                        included.insert(parent_path);
                    }
                }
            }

            let has_excluded_under = pending_files.iter()
                .filter(|pending_file| !included.contains(pending_file.path.as_str()))
                .flat_map(|pending_file| Self::parent_paths(&pending_file.path))
                .collect::<HashSet<_>>();
            let left_out = to_be_committed.iter()
                .copied()
                .filter(|path| matches!(by_path[path].pending_file_type, PendingFileType::Delete { .. }) && has_excluded_under.contains(path))
                .collect::<Vec<_>>();

            if left_out.is_empty() {
                return pending_files.iter()
                    .filter(|pending_file| included.contains(pending_file.path.as_str()))
                    .cloned()
                    .collect();
            }
            for path in left_out {
                to_be_committed.remove(path);
            }
        }
    }

    // Splits the pending files into the ones an undo takes and the paths it must leave alone, starting from the ones to be committed.
    // A to-be-committed item's pending deleted folders go in too, since it can't be restored without them, and so do
    // the folders it's in that a file replaced (changed, and no longer a folder).
    pub fn select_for_undo(pending_files: Vec<PendingFile>) -> (Vec<PendingFile>, HashSet<String>) {
        let mut included = HashSet::new();
        {
            let by_path = pending_files.iter().map(|pending_file| (pending_file.path.as_str(), pending_file)).collect::<HashMap<_, _>>();
            let is_gone = |parent: &PendingFile| match parent.pending_file_type {
                PendingFileType::Delete { .. } => true,
                PendingFileType::Changed { .. } => !parent.is_dir,
                _ => false,
            };
            for pending_file in pending_files.iter().filter(|pending_file| pending_file.to_be_committed) {
                included.insert(pending_file.path.clone());
                for parent_path in Self::parent_paths(&pending_file.path) {
                    if by_path.get(parent_path).is_some_and(|parent| is_gone(parent)) {
                        included.insert(parent_path.to_string());
                    }
                }
            }
        }

        let (to_undo, kept): (Vec<_>, Vec<_>) = pending_files.into_iter().partition(|pending_file| included.contains(&pending_file.path));
        (to_undo, kept.into_iter().map(|pending_file| pending_file.path).collect())
    }
}
