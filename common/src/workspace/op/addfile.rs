use std::{future::Future, path::PathBuf, pin::Pin};

use dioxus::prelude::*;

use crate::{open_workspace_db, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::WorkspaceId}, workspace_relative_path};

pub async fn add_file(workspace_dir: &PathBuf, file_path: &PathBuf, relative_path: String) -> Result<(), anyhow::Error> {
    info!("add_file() {:?}", file_path);
    
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let mut tx = workspace_db.transaction().await?;
    add_file_inner(&mut tx, workspace_dir, file_path.clone(), relative_path).await?;
    tx.commit().await?;

    Ok(())
}

fn add_file_inner<'a>(
    workspace_db: &'a mut dyn toasty::Executor,
    workspace_dir: &'a PathBuf,
    file_path: PathBuf,
    relative_path: String,
) -> Pin<Box<dyn Future<Output = Result<(), anyhow::Error>> + Send + 'a>> {
    Box::pin(async move {
        // Keep whether files that are already pending are to be committed, e.g. when refreshing
        let to_be_committed = PendingFile::filter_by_path(&relative_path).first().exec(workspace_db).await?.map_or(true, |pending_file| pending_file.to_be_committed);

        PendingFile::upsert_by_path(relative_path.clone())
            .pending_file_type(PendingFileType::Add)
            .is_dir(file_path.is_dir())
            .to_be_committed(to_be_committed)
            .workspace_id(WorkspaceId::default())
            .exec(workspace_db)
            .await?;

        if file_path.is_dir() {
            for entry in std::fs::read_dir(&file_path)? {
                let entry = entry?;
                let child_relative_path = workspace_relative_path(workspace_dir, &entry.path()).to_str().unwrap().to_string();
                add_file_inner(workspace_db, workspace_dir, entry.path(), child_relative_path).await?;
            }
        }

        Ok(())
    })
}
