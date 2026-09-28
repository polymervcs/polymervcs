use serde::{Deserialize, Serialize};

use crate::{db::file::FileId, get_workspace, workspace::workspace::{Workspace, WorkspaceId}};

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, toasty::Model)]
pub struct PendingFile {
    #[key]
    pub path: String,
    pub pending_file_type: PendingFileType,
    pub is_dir: bool,
    pub selected: bool,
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
}
