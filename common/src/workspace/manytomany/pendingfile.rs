use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{committedfile::CommittedFile, file::FileId, workspaceid::WorkspaceId}, get_workspace, paths::RepoPath, workspace::workspace::Workspace};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, toasty::Model)]
pub struct PendingFile {
    #[key]
    pub path: RepoPath,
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
    pub async fn get_descendants(db: &mut dyn toasty::Executor, file_path: &[String]) -> Result<Vec<PendingFile>, anyhow::Error> {
        Ok(get_workspace(db).await?
            .pending_files()
            .exec(db).await?
            .into_iter()
            // Only paths under file_path, not file_path itself
            .filter(|pending_file| pending_file.path.is_under(file_path))
            .collect::<Vec<_>>())
    }

    pub async fn has_any(db: &mut dyn toasty::Executor) -> Result<bool, anyhow::Error> {
        Ok(get_workspace(db).await?.pending_files().first().exec(db).await?.is_some())
    }

    // Where `path`, renamed from `renamed_file_id`, was: its folder, with the name it had there. Only the name comes from
    // the old path, as the folder it was in may itself have been renamed since.
    pub async fn renamed_from(db: &mut dyn toasty::Executor, path: &[String], renamed_file_id: &FileId) -> Result<RepoPath, anyhow::Error> {
        let old_path = CommittedFile::get_or_err(db, renamed_file_id).await?.path;
        let folder = path.split_last().map_or(&[][..], |(_, folder)| folder);
        Ok(folder.iter().map(String::as_str).chain(old_path.name()).collect())
    }

    pub fn renames<'a>(pending_files: impl IntoIterator<Item = &'a PendingFile>) -> HashMap<RepoPath, FileId> {
        pending_files.into_iter().filter_map(|pending_file| match pending_file.pending_file_type {
            PendingFileType::Renamed { renamed_file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id } => Some((pending_file.path.clone(), renamed_file_id)),
            _ => None,
        }).collect()
    }

    pub async fn unrename(db: &mut dyn toasty::Executor, path: &RepoPath, renames: &HashMap<RepoPath, FileId>) -> Result<RepoPath, anyhow::Error> {
        let mut unrenamed_path = path.clone();
        // Innermost first, so the part of the path before each one is still unchanged. A rename replaces one name, so
        // the number of names doesn't change either.
        for renamed_path in std::iter::once(path.names()).chain(path.parent_paths()) {
            let Some(renamed_file_id) = renames.get(renamed_path) else { continue; };
            unrenamed_path = unrenamed_path.moved(renamed_path, &Self::renamed_from(db, renamed_path, renamed_file_id).await?);
        }
        Ok(unrenamed_path)
    }

    pub async fn committed_path(workspace_db: &mut dyn toasty::Executor, db: &mut dyn toasty::Executor, path: &RepoPath) -> Result<RepoPath, anyhow::Error> {
        let mut parents = vec![];
        for parent_path in path.parent_paths() {
            parents.extend(PendingFile::filter_by_path(parent_path).first().exec(workspace_db).await?);
        }
        Self::unrename(db, path, &Self::renames(&parents)).await
    }

    // The pending files a commit takes, starting from the ones to be committed:
    // - A to-be-committed item's pending added/renamed folders go in too, since its path can't exist in the commit without them.
    // - A to-be-committed folder delete stays out while anything under it isn't taken, since committing it would delete those too.
    //   The folders only it pulled in then stay out as well, so the commit doesn't take changes that nothing to be committed needs.
    #[must_use]
    pub fn select_for_commit(pending_files: &[PendingFile]) -> Vec<PendingFile> {
        let by_path = pending_files.iter().map(|pending_file| (pending_file.path.names(), pending_file)).collect::<HashMap<_, _>>();

        let mut to_be_committed = pending_files.iter()
            .filter(|pending_file| pending_file.to_be_committed)
            .map(|pending_file| pending_file.path.names())
            .collect::<HashSet<_>>();
        // Leaving out a folder delete can leave out folders it pulled in, and so more folder deletes above them
        loop {
            let mut included = to_be_committed.clone();
            for &path in &to_be_committed {
                for parent_path in crate::paths::parent_paths(path) {
                    if by_path.get(parent_path).is_some_and(|parent| matches!(parent.pending_file_type, PendingFileType::Add | PendingFileType::Renamed { .. } | PendingFileType::RenamedAndChanged { .. })) {
                        included.insert(parent_path);
                    }
                }
            }

            let has_excluded_under = pending_files.iter()
                .filter(|pending_file| !included.contains(pending_file.path.names()))
                .flat_map(|pending_file| pending_file.path.parent_paths())
                .collect::<HashSet<_>>();
            let left_out = to_be_committed.iter()
                .copied()
                .filter(|path| by_path.get(path).is_some_and(|pending_file| matches!(pending_file.pending_file_type, PendingFileType::Delete { .. })) && has_excluded_under.contains(path))
                .collect::<Vec<_>>();

            if left_out.is_empty() {
                return pending_files.iter()
                    .filter(|pending_file| included.contains(pending_file.path.names()))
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
    #[must_use]
    pub fn select_for_undo(pending_files: Vec<PendingFile>) -> (Vec<PendingFile>, HashSet<RepoPath>) {
        let mut included = HashSet::new();
        {
            let by_path = pending_files.iter().map(|pending_file| (pending_file.path.names(), pending_file)).collect::<HashMap<_, _>>();
            let is_gone = |parent: &PendingFile| match parent.pending_file_type {
                PendingFileType::Delete { .. } => true,
                PendingFileType::Changed { .. } => !parent.is_dir,
                _ => false,
            };
            for pending_file in pending_files.iter().filter(|pending_file| pending_file.to_be_committed) {
                included.insert(pending_file.path.clone());
                for parent_path in pending_file.path.parent_paths() {
                    if by_path.get(parent_path).is_some_and(|parent| is_gone(parent)) {
                        included.insert(RepoPath::from(parent_path));
                    }
                }
            }
        }

        let (to_undo, kept): (Vec<_>, Vec<_>) = pending_files.into_iter().partition(|pending_file| included.contains(&pending_file.path));
        (to_undo, kept.into_iter().map(|pending_file| pending_file.path).collect())
    }
}
