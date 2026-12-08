use std::collections::{HashMap, HashSet};

use serde::{Deserialize, Serialize};

use crate::{db::{file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, op::merge::ConflictResolution}, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::WorkspaceId}};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub struct MergedFile {
    pub path: String,
    pub merged_file_type: MergedFileType,
    pub is_dir: bool,
    pub resolution: Option<ConflictResolution>,
    pub entry: Option<FileEntry>,
    pub pre_merge: Option<PreMergeFile>,
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
pub enum MergedFileType {
    Add { added_file_id: FileId },
    Changed { changed_file_id: FileId },
    Delete { delete_file_id: FileId },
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
    pub fn file_id(&self) -> FileId {
        match self {
            MergedFileType::Add { added_file_id: file_id } | MergedFileType::Changed { changed_file_id: file_id } | MergedFileType::Delete { delete_file_id: file_id } => *file_id,
        }
    }
}

impl MergedFile {
    pub fn get<'a>(merged_files: &'a [MergedFile], path: &str) -> MergedPath<'a> {
        if let Some(merged_file) = merged_files.iter().find(|merged_file| merged_file.path == path) {
            return MergedPath::Merged(merged_file);
        }
        let deleted_paths = merged_files.iter().filter(|merged_file| merged_file.entry.is_none()).map(|merged_file| merged_file.path.as_str()).collect::<HashSet<_>>();
        match PendingFile::parent_paths(path).any(|parent_path| deleted_paths.contains(parent_path)) {
            true => MergedPath::InDeletedFolder,
            false => MergedPath::Unmerged,
        }
    }

    pub fn pending_file_type(&self) -> PendingFileType {
        match self.merged_file_type {
            MergedFileType::Add { .. } => PendingFileType::Add,
            MergedFileType::Changed { changed_file_id } => PendingFileType::Changed { changed_file_id },
            MergedFileType::Delete { delete_file_id } => PendingFileType::Delete { delete_file_id },
        }
    }

    pub fn writes_under(merged_files: &[MergedFile], path: &str) -> Vec<(String, FileEntry)> {
        merged_files.iter()
            .filter(|merged_file| is_at_or_under(&merged_file.path, path))
            .filter_map(|merged_file| Some((merged_file.path.clone(), merged_file.entry.clone()?)))
            .collect()
    }

    pub fn touches(merged_files: &[MergedFile], path: &str) -> bool {
        merged_files.iter().any(|merged_file| is_at_or_under(&merged_file.path, path)) || !matches!(Self::get(merged_files, path), MergedPath::Unmerged)
    }

    pub fn find_changed_since<'a>(merged_files: &[MergedFile], pending_files: &'a [PendingFile]) -> Option<&'a PendingFile> {
        pending_files.iter()
            .filter(|pending_file| !is_folder_change(pending_file))
            .find(|pending_file| merged_files.iter().any(|merged_file| is_at_or_under(&merged_file.path, &pending_file.path) || is_at_or_under(&pending_file.path, &merged_file.path)))
    }
}

impl PendingFile {
    pub async fn base_file_id(workspace_db: &mut dyn toasty::Executor, db: &mut dyn toasty::Executor, working_root: Option<&Ancestry>, merged_files: &[MergedFile], path: &str) -> Result<Option<FileId>, anyhow::Error> {
        match MergedFile::get(merged_files, path) {
            MergedPath::Merged(MergedFile { merged_file_type, entry: Some(_), .. }) => Ok(Some(merged_file_type.file_id())),
            MergedPath::Merged(_) | MergedPath::InDeletedFolder => Ok(None),
            MergedPath::Unmerged => {
                let Some(working_root) = working_root else { return Ok(None) };
                let committed_path = PendingFile::committed_path(workspace_db, db, path).await?;
                Ok(Ancestry::get_at_path(db, working_root, &committed_path).await?.map(|ancestry| ancestry.child_file_id))
            },
        }
    }

    pub fn flatten(merged_files: &[MergedFile], pending_files: &[PendingFile]) -> Vec<PendingFile> {
        let pending_by_path = pending_files.iter().map(|pending_file| (pending_file.path.as_str(), pending_file)).collect::<HashMap<_, _>>();
        let pending_deleted = pending_files.iter()
            .filter(|pending_file| matches!(pending_file.pending_file_type, PendingFileType::Delete { .. }))
            .map(|pending_file| pending_file.path.as_str())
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
                (MergedFileType::Add { .. }, _) => PendingFileType::Add,
                (MergedFileType::Changed { changed_file_id: file_id } | MergedFileType::Delete { delete_file_id: file_id }, PendingFileType::Delete { .. }) => PendingFileType::Delete { delete_file_id: *file_id },
                (MergedFileType::Changed { changed_file_id: file_id } | MergedFileType::Delete { delete_file_id: file_id }, _) => PendingFileType::Changed { changed_file_id: *file_id },
            };
            flattened.push(PendingFile { pending_file_type, ..pending_file.clone() });
        }

        for merged_file in merged_files {
            if pending_by_path.contains_key(merged_file.path.as_str()) { continue; }
            if PendingFile::parent_paths(&merged_file.path).any(|parent_path| pending_deleted.contains(parent_path)) { continue; }
            flattened.push(PendingFile {
                path: merged_file.path.clone(),
                pending_file_type: merged_file.pending_file_type(),
                is_dir: merged_file.is_dir,
                to_be_committed: true,
                workspace_id: WorkspaceId::default(),
                workspace: Default::default(),
            });
        }

        flattened
    }
}

pub fn is_folder_change(pending_file: &PendingFile) -> bool {
    pending_file.is_dir && matches!(pending_file.pending_file_type, PendingFileType::Changed { .. })
}

fn is_at_or_under(path: &str, folder: &str) -> bool {
    path.strip_prefix(folder).is_some_and(|rest| rest.is_empty() || rest.starts_with(['/', '\\']))
}

#[cfg(test)]
mod tests {
    use rstest::rstest;

    use super::*;

    #[rstest]
    #[case::the_folder_itself("a", "a", true)]
    #[case::a_file_in_it("a/b.txt", "a", true)]
    #[case::deeper("a/b/c.txt", "a", true)]
    #[case::a_name_starting_with_it("a2", "a", false)]
    #[case::in_a_folder_starting_with_it("a2/b.txt", "a", false)]
    #[case::a_folder_it_is_in("a", "a/b", false)]
    #[case::a_sibling("a/c", "a/b", false)]
    // Paths in the workspace can come with "\" on Windows, so it counts as a separator everywhere
    #[case::under_it_with_a_backslash("a\\b.txt", "a", true)]
    #[case::deeper_with_a_backslash("a/b\\c.txt", "a/b", true)]
    fn is_at_or_under_checks_whole_names(#[case] path: &str, #[case] folder: &str, #[case] expected: bool) {
        assert_eq!(is_at_or_under(path, folder), expected);
    }
}
