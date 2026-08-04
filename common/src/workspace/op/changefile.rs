use std::path::PathBuf;

use crate::{db::{commit::Commit, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::WorkspaceId}, workspace_relative_path};

pub async fn change_file(workspace_dir: &PathBuf, file_path: &PathBuf) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent.0;
    let mut db = open_db(workspace_dir).await?;

    let path = workspace_relative_path(&workspace_dir, file_path).to_str().unwrap().to_string();

    match working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(&mut db).await? {
                let Some(prev_root_from_branch) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &parent_commit.root_file_id).first().exec(&mut db).await? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &parent_commit.root_file_id)));
                };
                create_pending_file(&mut db, &mut workspace_db, file_path, &prev_root_from_branch, path).await?;
            }
        },
        Parent::Commit(commit_id) => {
            if let Some(commit) = Commit::filter_by_commit_id(&commit_id).first().exec(&mut db).await? {
                let Some(prev_root_from_commit) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &commit.root_file_id).first().exec(&mut db).await? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                };
                create_pending_file(&mut db, &mut workspace_db, file_path, &prev_root_from_commit, path).await?;
            }
        },
    }

    // Path should have already been deleted on disk
    Ok(())
}

async fn create_pending_file(db: &mut dyn toasty::Executor, workspace_db: &mut dyn toasty::Executor, file_path: &PathBuf, root: &Ancestry, path: String) -> Result<(), PVCSError> {
    if let Some(ancestry) = Ancestry::get_at_path(db, root, &path).await? {
        if PendingFile::filter_by_file_path(&path).first().exec(workspace_db).await?.is_none() {
            toasty::create!(PendingFile {
                file_path: path,
                pending_file_type: PendingFileType::Changed { changed_file_id: ancestry.child_file_id },
                is_dir: file_path.is_dir(),
                selected: true,
                workspace_id: WorkspaceId::default(),
            }).exec(workspace_db).await?;
        }
    }

    Ok(())
}
