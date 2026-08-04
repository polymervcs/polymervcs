use std::path::PathBuf;

use crate::{db::{commit::Commit, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendingFile, PendingFileType}, workspace_absolute_path};

pub async fn rename_file(workspace_dir: &PathBuf, from_path: &String, to_path: String) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent.0;
    let db = open_db(&workspace_dir)?;
    let db_r = db.r_transaction()?;

    if let Some(mut pending_file) = PendingFile::get(&mut workspace_db, from_path).await? {
        match pending_file.pending_file_type.clone() {
            PendingFileType::Add => {
                pending_file.update().file_path(to_path).exec(&mut workspace_db).await?;
            },
            PendingFileType::Changed { changed_file_id } => {
                pending_file.update()
                    .file_path(to_path)
                    .pending_file_type(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: changed_file_id })
                    .exec(&mut workspace_db).await?;
            },
            PendingFileType::Renamed { renamed_file_id } => {
                pending_file.update()
                    .file_path(to_path)
                    .pending_file_type(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id })
                    .exec(&mut workspace_db).await?;
            },
            PendingFileType::RenamedAndChanged { .. } => {
                pending_file.update().file_path(to_path).exec(&mut workspace_db).await?;
            },
            PendingFileType::Delete { .. } => {},
        }
    } else {
        match working_parent {
            Parent::Branch(branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                if let Some(commit) = Commit::get(&db_r, &commit_id)? {
                    let Some(prev_root_from_commit) = Ancestry::get(&db_r, &None, &commit.root_file_id)? else {
                        return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                    };
                    let ancestry = Ancestry::get_at_path(&db_r, &prev_root_from_commit, &from_path)?.unwrap();
                    toasty::create!(PendingFile {
                        file_path: to_path.clone(),
                        pending_file_type: PendingFileType::Renamed { renamed_file_id: ancestry.child_file_id },
                        is_dir: workspace_absolute_path(&workspace_dir, &to_path).is_dir(),
                        selected: true,
                    }).exec(&mut workspace_db).await?;
                }
            },
        }
    }

    Ok(())
}
