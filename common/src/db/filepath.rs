use serde::{Deserialize, Serialize};

use crate::{db::file::FileId};

#[derive(Serialize, Deserialize, PartialEq, Debug, Default, Clone, toasty::Model)]
pub struct FilePath {
    #[key]
    pub file_id: FileId,
    #[index]
    pub creation_time: jiff::Timestamp,
    #[index]
    pub revision: u64,
    pub path: String,
}

impl FilePath {
    pub async fn get_or_err(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FilePath, anyhow::Error> {
        let Some(path) = FilePath::filter_by_file_id(file_id).first().exec(db).await? else {
            return Err(anyhow::anyhow!("Path with {:?} not found", &file_id));
        };

        Ok(path)
    }

    // The folders `path` is in, innermost first, not including the root
    pub fn parent_paths(path: &str) -> impl Iterator<Item = &str> {
        std::iter::successors(Some(path), |path| path.rfind(['/', '\\']).map(|i| &path[..i])).skip(1)
    }
}
