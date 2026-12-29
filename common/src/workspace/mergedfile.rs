use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, op::merge::ConflictResolution, workspaceid::WorkspaceId}, paths::RepoPath, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}}};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct MergedFile {
    pub path: RepoPath,
    pub merged_file_type: MergedFileType,
    pub resolution: Option<ConflictResolution>,
    pub pre_merge: Option<PreMergeFile>,
}

/// What the merge did at a path. An add or a change has what it wrote there, and a delete only whether it was a folder.
#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub enum MergedFileType {
    Add { added_file_id: FileId, entry: FileEntry },
    Changed { changed_file_id: FileId, entry: FileEntry },
    Delete { delete_file_id: FileId, is_dir: bool },
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct PreMergeFile {
    pub pending_file_type: PendingFileType,
    pub is_dir: bool,
    pub to_be_committed: bool,
    pub entry: Option<FileEntry>,
}

pub enum MergedPath<'a> {
    Merged(&'a MergedFile),
    InDeletedFolder,
    Unmerged,
}

impl MergedFileType {
    #[must_use]
    pub fn file_id(&self) -> FileId {
        match self {
            MergedFileType::Add { added_file_id: file_id, .. } | MergedFileType::Changed { changed_file_id: file_id, .. } | MergedFileType::Delete { delete_file_id: file_id, .. } => *file_id,
        }
    }

    /// What the merge wrote, which a delete has none of
    #[must_use]
    pub fn entry(&self) -> Option<&FileEntry> {
        match self {
            MergedFileType::Add { entry, .. } | MergedFileType::Changed { entry, .. } => Some(entry),
            MergedFileType::Delete { .. } => None,
        }
    }

    #[must_use]
    pub fn is_dir(&self) -> bool {
        match self {
            MergedFileType::Add { entry, .. } | MergedFileType::Changed { entry, .. } => entry.is_dir(),
            MergedFileType::Delete { is_dir, .. } => *is_dir,
        }
    }
}

impl MergedFile {
    #[must_use]
    pub fn entry(&self) -> Option<&FileEntry> {
        self.merged_file_type.entry()
    }

    #[must_use]
    pub fn is_dir(&self) -> bool {
        self.merged_file_type.is_dir()
    }

    #[must_use]
    pub fn get<'a>(merged_files: &'a [MergedFile], path: &[String]) -> MergedPath<'a> {
        if let Some(merged_file) = merged_files.iter().find(|merged_file| merged_file.path == path) {
            return MergedPath::Merged(merged_file);
        }
        let deleted_paths = merged_files.iter().filter(|merged_file| merged_file.entry().is_none()).map(|merged_file| merged_file.path.names()).collect::<HashSet<_>>();
        match crate::paths::parent_paths(path).any(|parent_path| deleted_paths.contains(parent_path)) {
            true => MergedPath::InDeletedFolder,
            false => MergedPath::Unmerged,
        }
    }

    #[must_use]
    pub fn pending_file_type(&self) -> PendingFileType {
        match self.merged_file_type {
            MergedFileType::Add { .. } => PendingFileType::Add,
            MergedFileType::Changed { changed_file_id, .. } => PendingFileType::Changed { changed_file_id },
            MergedFileType::Delete { delete_file_id, .. } => PendingFileType::Delete { delete_file_id },
        }
    }

    #[must_use]
    pub fn writes_under(merged_files: &[MergedFile], path: &[String]) -> Vec<(RepoPath, FileEntry)> {
        merged_files.iter()
            .filter(|merged_file| merged_file.path.is_at_or_under(path))
            .filter_map(|merged_file| Some((merged_file.path.clone(), merged_file.entry()?.clone())))
            .collect()
    }

    #[must_use]
    pub fn touches(merged_files: &[MergedFile], path: &[String]) -> bool {
        merged_files.iter().any(|merged_file| merged_file.path.is_at_or_under(path)) || !matches!(Self::get(merged_files, path), MergedPath::Unmerged)
    }

    #[must_use]
    pub fn find_changed_since<'a>(merged_files: &[MergedFile], pending_files: &'a [PendingFile]) -> Option<&'a PendingFile> {
        pending_files.iter()
            .filter(|pending_file| !is_folder_change(pending_file))
            .find(|pending_file| merged_files.iter().any(|merged_file| merged_file.path.is_at_or_under(&pending_file.path) || pending_file.path.is_at_or_under(&merged_file.path)))
    }
}

impl PendingFile {
    pub async fn base_file_id(workspace_db: &mut dyn toasty::Executor, db: &mut dyn toasty::Executor, working_root: Option<&Ancestry>, merged_files: &[MergedFile], path: &RepoPath) -> Result<Option<FileId>, anyhow::Error> {
        match MergedFile::get(merged_files, path) {
            MergedPath::Merged(MergedFile { merged_file_type: MergedFileType::Delete { .. }, .. }) | MergedPath::InDeletedFolder => Ok(None),
            MergedPath::Merged(merged_file) => Ok(Some(merged_file.merged_file_type.file_id())),
            MergedPath::Unmerged => {
                let Some(working_root) = working_root else { return Ok(None) };
                let committed_path = PendingFile::committed_path(workspace_db, db, path).await?;
                Ok(Ancestry::get_at_path(db, working_root, &committed_path).await?.map(|ancestry| ancestry.child_file_id))
            },
        }
    }

    pub async fn base_is_dir(db: &mut dyn toasty::Executor, merged_files: &[MergedFile], path: &[String], base_file_id: FileId) -> Result<bool, anyhow::Error> {
        match MergedFile::get(merged_files, path) {
            MergedPath::Merged(MergedFile { merged_file_type: MergedFileType::Add { entry, .. } | MergedFileType::Changed { entry, .. }, .. }) => Ok(entry.is_dir()),
            _ => Ok(CommittedFile::get_by_file_id(db, &base_file_id).await?.entry.0.is_dir()),
        }
    }

    #[must_use]
    pub fn flatten(workspace_id: WorkspaceId, merged_files: &[MergedFile], pending_files: &[PendingFile]) -> Vec<PendingFile> {
        let pending_by_path = pending_files.iter().map(|pending_file| (pending_file.path.names(), pending_file)).collect::<HashMap<_, _>>();
        let pending_deleted = pending_files.iter()
            .filter(|pending_file| matches!(pending_file.pending_file_type, PendingFileType::Delete { .. }))
            .map(|pending_file| pending_file.path.names())
            .collect::<HashSet<_>>();

        let mut flattened = vec![];
        for pending_file in pending_files {
            let MergedPath::Merged(merged_file) = MergedFile::get(merged_files, &pending_file.path) else {
                flattened.push(pending_file.clone());
                continue;
            };
            let pending_file_type = match (&merged_file.merged_file_type, &pending_file.pending_file_type) {
                (_, PendingFileType::Renamed { .. } | PendingFileType::RenamedAndChanged { .. }) => pending_file.pending_file_type.clone(),
                (MergedFileType::Add { .. }, PendingFileType::Delete { .. }) => continue,
                // A folder the merge deleted is back as a folder, which is as committed. What it held is merged as
                // deleted on its own, and what's in it now is pending on its own.
                (MergedFileType::Delete { is_dir: true, .. }, PendingFileType::Add) if pending_file.is_dir => continue,
                (MergedFileType::Add { .. }, _) => PendingFileType::Add,
                (MergedFileType::Changed { changed_file_id: file_id, .. } | MergedFileType::Delete { delete_file_id: file_id, .. }, PendingFileType::Delete { .. }) => PendingFileType::Delete { delete_file_id: *file_id },
                (MergedFileType::Changed { changed_file_id: file_id, .. } | MergedFileType::Delete { delete_file_id: file_id, .. }, _) => PendingFileType::Changed { changed_file_id: *file_id },
            };
            flattened.push(PendingFile { pending_file_type, ..pending_file.clone() });
        }

        for merged_file in merged_files {
            if pending_by_path.contains_key(merged_file.path.names()) { continue; }
            // In a folder deleted since, what the merge added is gone, and what the workspace had is deleted with the
            // folder, as everything in a deleted folder is
            let pending_file_type = match (merged_file.path.parent_paths().any(|parent_path| pending_deleted.contains(parent_path)), &merged_file.merged_file_type) {
                (false, _) => merged_file.pending_file_type(),
                (true, MergedFileType::Add { .. }) => continue,
                (true, MergedFileType::Changed { changed_file_id: file_id, .. } | MergedFileType::Delete { delete_file_id: file_id, .. }) => PendingFileType::Delete { delete_file_id: *file_id },
            };
            flattened.push(PendingFile {
                path: merged_file.path.clone(),
                pending_file_type,
                is_dir: merged_file.is_dir(),
                to_be_committed: true,
                workspace_id,
                workspace: Default::default(),
            });
        }

        flattened
    }
}

#[must_use]
pub fn is_folder_change(pending_file: &PendingFile) -> bool {
    pending_file.is_dir && matches!(pending_file.pending_file_type, PendingFileType::Changed { .. })
}
