use std::path::PathBuf;
use dioxus::prelude::*;
use toasty::Db;

use crate::{db::{commit::Commit, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::WorkspaceId}, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent;
    let mut db = open_db(&workspace_dir).await?;

    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();

    let commit = match working_parent {
        Parent::Branch(branch_id) => branch_id.get_parent_commit(&mut db).await?,
        Parent::Commit(commit_id) => Commit::filter_by_commit_id(&commit_id).first().exec(&mut db).await?,
    };

    if let Some(commit) = commit {
        add_pending_delete(&mut workspace_db, &mut db, &commit, &path).await?
    } else {
        PendingFile::delete_by_path(&mut workspace_db, &path).await?;
    }

    Ok(())
}

async fn add_pending_delete(workspace_db: &mut Db, db: &mut Db, commit: &Commit, path: &String) -> Result<(), anyhow::Error>{
    let Some(prev_root_from_commit) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &commit.root_file_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Ancestry {:?} does not exist", &commit.root_file_id));
    };

    let Some(ancestry) = Ancestry::get_at_path(db, &prev_root_from_commit, &path).await? else {
        // Never committed, so it was only a pending add
        PendingFile::delete_by_path(workspace_db, path).await?;
        return Ok(());
    };
    let committed_file = ancestry.committed_file().exec(db).await?;

    // Keep the selection of files that are already pending, e.g. when refreshing
    let selected = PendingFile::filter_by_path(path).first().exec(workspace_db).await?.map_or(true, |pending_file| pending_file.selected);

    PendingFile::upsert_by_path(path.clone())
        .pending_file_type(PendingFileType::Delete { delete_file_id: ancestry.child_file_id })
        .is_dir(committed_file.entry.0.is_dir())
        .selected(selected)
        .workspace_id(WorkspaceId::default())
        .exec(workspace_db)
        .await?;

    Ok(())
}
