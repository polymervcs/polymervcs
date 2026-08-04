use std::path::PathBuf;

use crate::{db::{commit::Commit, committedfile::CommittedFile, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::manytomany::pendingfile::{PendingFile, PendingFileType}, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent.0;
    let db = open_db(&workspace_dir)?;
    let db_r = db.r_transaction()?;

    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();

    tracing::debug!("delete_file() working_parent: {:?}", working_parent);
    match working_parent {
        Parent::Branch(branch_id) => todo!(),
        Parent::Commit(commit_id) => {
            if let Some(commit) = Commit::get(&db_r, &commit_id)? {
                let Some(prev_root_from_commit) = Ancestry::get(&db_r, &None, &commit.root_file_id)? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                };

                let ancestry = Ancestry::get_at_path(&db_r, &prev_root_from_commit, &path)?.unwrap();
                let committed_file = CommittedFile::get(&db_r, &ancestry.child_file_id)?.unwrap();

                tracing::debug!("delete_file() PendingFile delete");
                toasty::create!(PendingFile {
                    file_path: path.clone(),
                    pending_file_type: PendingFileType::Delete { delete_file_id: ancestry.child_file_id },
                    is_dir: committed_file.entry.is_dir(),
                    selected: true,
                }).exec(&mut workspace_db).await?;
            }
        },
    }

    // Path should have already been deleted on disk
    Ok(())
}
