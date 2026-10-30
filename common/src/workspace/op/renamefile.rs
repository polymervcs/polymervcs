use std::path::PathBuf;

use crate::{db::manytomany::ancestry::Ancestry, get_workspace, open_db, open_workspace_db, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::MergedFile, op::{addfile::add_file, deletefile::delete_file}, workspace::WorkspaceId}, workspace_absolute_path};

pub async fn rename_file(workspace_dir: &PathBuf, from_path: &String, to_path: String) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let working_parent = workspace.working_parent.clone();

    if MergedFile::touches(workspace.merged_files(), from_path) || MergedFile::touches(workspace.merged_files(), &to_path) {
        delete_file(workspace_dir, &workspace_absolute_path(workspace_dir, from_path)).await?;
        return add_file(workspace_dir, &workspace_absolute_path(workspace_dir, &to_path), to_path).await;
    }

    let mut db = open_db(&workspace_dir).await?;

    let mut tx = workspace_db.transaction().await?;

    if let Some(mut pending_file) = PendingFile::filter_by_path(from_path).first().exec(&mut tx).await? {
        match pending_file.pending_file_type.clone() {
            PendingFileType::Add => {
                pending_file.update().path(to_path.clone()).exec(&mut tx).await?;
            },
            PendingFileType::Changed { changed_file_id } => {
                pending_file.update()
                    .path(to_path.clone())
                    .pending_file_type(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: changed_file_id })
                    .exec(&mut tx).await?;
            },
            PendingFileType::Renamed { renamed_file_id } => {
                if PendingFile::renamed_from(&mut db, &to_path, &renamed_file_id).await? == to_path {
                    pending_file.delete().exec(&mut tx).await?;
                } else {
                    pending_file.update().path(to_path.clone()).exec(&mut tx).await?;
                }
            },
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                if PendingFile::renamed_from(&mut db, &to_path, &renamed_and_changed_file_id).await? == to_path {
                    pending_file.update()
                        .path(to_path.clone())
                        .pending_file_type(PendingFileType::Changed { changed_file_id: renamed_and_changed_file_id })
                        .exec(&mut tx).await?;
                } else {
                    pending_file.update().path(to_path.clone()).exec(&mut tx).await?;
                }
            },
            PendingFileType::Delete { .. } => {},
        }
    } else {
        let not_found = || anyhow::anyhow!("{:?} is neither pending nor in the working commit", from_path);
        let working_root = Ancestry::get_working_root(&mut db, &working_parent).await?.ok_or_else(not_found)?;
        let committed_path = PendingFile::committed_path(&mut tx, &mut db, from_path).await?;
        let ancestry = Ancestry::get_at_path(&mut db, &working_root, &committed_path).await?.ok_or_else(not_found)?;
        toasty::create!(PendingFile {
            path: to_path.clone(),
            pending_file_type: PendingFileType::Renamed { renamed_file_id: ancestry.child_file_id },
            is_dir: workspace_absolute_path(&workspace_dir, &to_path).is_dir(),
            to_be_committed: true,
            workspace_id: WorkspaceId::default(),
        }).exec(&mut tx).await?;
    }

    for mut descendant in PendingFile::get_descendants(&mut tx, from_path).await? {
        let path = format!("{to_path}{}", &descendant.path[from_path.len()..]);
        descendant.update().path(path).exec(&mut tx).await?;
    }

    tx.commit().await?;

    Ok(())
}

