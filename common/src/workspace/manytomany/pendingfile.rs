use crate::{db::file::FileId, pvcserror::PVCSError};

#[derive(Debug, Clone, PartialEq, toasty::Model)]
pub struct PendingFile {
    #[key]
    pub file_path: String,
    pub pending_file_type: PendingFileType,
    pub is_dir: bool,
    pub selected: bool,
}

#[derive(Debug, Clone, PartialEq, toasty::Embed)]
pub enum PendingFileType {
    Add,
    Changed { changed_file_id: FileId },
    Renamed { renamed_file_id: FileId },
    RenamedAndChanged { renamed_and_changed_file_id: FileId },
    Delete { delete_file_id: FileId },
}

impl PendingFile {
    pub async fn get(db: &mut dyn toasty::Executor, file_path: &str) -> Result<Option<PendingFile>, PVCSError> {
        Ok(PendingFile::filter_by_file_path(file_path).first().exec(db).await?)
    }

    pub async fn get_descendants(db: &mut dyn toasty::Executor, file_path: &str) -> Result<Vec<PendingFile>, PVCSError> {
        Ok(PendingFile::all()
            .exec(db).await?
            .into_iter()
            .filter(|pending_file| pending_file.file_path != file_path && pending_file.file_path.starts_with(file_path)) //Remove the path itself
            .collect::<Vec<_>>())
    }

    pub async fn get_all(db: &mut dyn toasty::Executor) -> Result<Vec<PendingFile>, PVCSError> {
        Ok(PendingFile::all().exec(db).await?)
    }

    pub async fn has_any(db: &mut dyn toasty::Executor) -> Result<bool, PVCSError> {
        Ok(PendingFile::all().first().exec(db).await?.is_some())
    }
}
