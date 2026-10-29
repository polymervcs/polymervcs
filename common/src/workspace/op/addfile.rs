use std::{future::Future, path::PathBuf, pin::Pin};

use dioxus::prelude::*;

use crate::{db::{file::FileId, manytomany::ancestry::Ancestry}, get_workspace, open_db, open_workspace_db, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::WorkspaceId}, workspace_relative_path};

pub async fn add_file(workspace_dir: &PathBuf, file_path: &PathBuf, relative_path: String) -> Result<(), anyhow::Error> {
    info!("add_file() {:?}", file_path);

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent;
    let mut db = open_db(workspace_dir).await?;
    let working_root = Ancestry::get_working_root(&mut db, &working_parent).await?;

    let mut tx = workspace_db.transaction().await?;
    add_file_inner(&mut tx, &mut db, workspace_dir, working_root.as_ref(), file_path.clone(), relative_path, true).await?;
    tx.commit().await?;

    Ok(())
}

fn add_file_inner<'a>(
    workspace_db: &'a mut dyn toasty::Executor,
    db: &'a mut dyn toasty::Executor,
    workspace_dir: &'a PathBuf,
    working_root: Option<&'a Ancestry>,
    file_path: PathBuf,
    relative_path: String,
    // False under a folder that isn't in the working commit, since nothing under it can be either
    may_be_committed: bool,
) -> Pin<Box<dyn Future<Output = Result<(), anyhow::Error>> + Send + 'a>> {
    Box::pin(async move {
        let pending_file = PendingFile::filter_by_path(&relative_path).first().exec(workspace_db).await?;
        let to_be_committed = pending_file.as_ref().map_or(true, |pending_file| pending_file.to_be_committed);
        let committed_file_id = match may_be_committed {
            true => committed_file_id(workspace_db, db, working_root, &relative_path).await?,
            false => None,
        };

        // Editors often save by replacing the file, or by deleting it and writing it again, so a file that was already there is changed rather than added
        let pending_file_type = match (pending_file.map(|pending_file| pending_file.pending_file_type), committed_file_id) {
            _ if file_path.is_dir() => PendingFileType::Add,
            (Some(PendingFileType::Changed { .. } | PendingFileType::RenamedAndChanged { .. }), _) => return Ok(()),
            (Some(PendingFileType::Renamed { renamed_file_id }), _) => PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id },
            (_, Some(changed_file_id)) => PendingFileType::Changed { changed_file_id },
            _ => PendingFileType::Add,
        };

        PendingFile::upsert_by_path(relative_path.clone())
            .pending_file_type(pending_file_type)
            .is_dir(file_path.is_dir())
            .to_be_committed(to_be_committed)
            .workspace_id(WorkspaceId::default())
            .exec(workspace_db)
            .await?;

        if file_path.is_dir() {
            for entry in std::fs::read_dir(&file_path)? {
                let entry = entry?;
                let child_relative_path = workspace_relative_path(workspace_dir, &entry.path()).to_str().unwrap().to_string();
                add_file_inner(workspace_db, db, workspace_dir, working_root, entry.path(), child_relative_path, committed_file_id.is_some()).await?;
            }
        }

        Ok(())
    })
}

async fn committed_file_id(workspace_db: &mut dyn toasty::Executor, db: &mut dyn toasty::Executor, working_root: Option<&Ancestry>, path: &str) -> Result<Option<FileId>, anyhow::Error> {
    let Some(working_root) = working_root else { return Ok(None) };
    let committed_path = PendingFile::committed_path(workspace_db, db, path).await?;
    Ok(Ancestry::get_at_path(db, working_root, &committed_path).await?.map(|ancestry| ancestry.child_file_id))
}
