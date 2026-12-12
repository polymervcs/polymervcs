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
            return Err(anyhow::anyhow!("Path with {:?} not found", file_id));
        };

        Ok(path)
    }

    // The folders `path` is in, innermost first, not including the root. Only `/` separates names: elsewhere than
    // Windows, `\` can be part of one.
    pub fn parent_paths(path: &str) -> impl Iterator<Item = &str> {
        std::iter::successors(Some(path), |path| path.rfind('/').map(|i| &path[..i])).skip(1)
    }

    /// Refuses a path no commit may have. Every client writes a commit's paths under its workspace folder, so a path
    /// that, on any system, would be written outside that folder or into its `.pvcs` folder would let one commit
    /// overwrite other users' files or their workspace database, and one that Windows can't write would stop every
    /// Windows client from syncing, switching or merging it. The server checks the paths of each commit it's sent,
    /// and clients check what they sync, in case a server didn't.
    ///
    /// A path is names separated by `/`, relative to the workspace folder; the root is `""`. Each name is checked by
    /// [`paths::component`](crate::paths::component()), on every system.
    pub fn check_path(path: &str) -> Result<(), anyhow::Error> {
        if path.is_empty() { return Ok(()); }
        for name in path.split('/') {
            if let Err(err) = crate::paths::component(name) {
                return Err(anyhow::anyhow!("The path {path:?} can't be committed: {name:?} {err}"));
            }
        }
        Ok(())
    }
}
