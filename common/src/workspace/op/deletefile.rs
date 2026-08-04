use std::path::PathBuf;

use crate::{db::{commit::Commit, committedfile::CommittedFile, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::WorkspaceId}, workspace_relative_path};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent.0;
    let mut db = open_db(&workspace_dir).await?;

    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();

    tracing::debug!("delete_file() working_parent: {:?}", working_parent);
    match working_parent {
        Parent::Branch(_branch_id) => todo!(),
        Parent::Commit(commit_id) => {
            if let Some(commit) = Commit::get(&mut db, &commit_id).await? {
                let Some(prev_root_from_commit) = Ancestry::get(&mut db, &FileId::default(), &commit.root_file_id).await? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                };

                let ancestry = Ancestry::get_at_path(&mut db, &prev_root_from_commit, &path).await?.unwrap();
                let committed_file = CommittedFile::get(&mut db, &ancestry.child_file_id).await?.unwrap();

                tracing::debug!("delete_file() PendingFile delete");
                toasty::create!(PendingFile {
                    file_path: path.clone(),
                    pending_file_type: PendingFileType::Delete { delete_file_id: ancestry.child_file_id },
                    is_dir: committed_file.entry.0.is_dir(),
                    selected: true,
                    workspace_id: WorkspaceId::default(),
                }).exec(&mut workspace_db).await?;
            }
        },
    }

    // Path should have already been deleted on disk
    Ok(())
}
