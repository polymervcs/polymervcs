use std::path::PathBuf;

use crate::{db::{commit::Commit, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::WorkspaceId}, workspace_absolute_path};

pub async fn rename_file(workspace_dir: &PathBuf, from_path: &String, to_path: String) -> Result<(), PVCSError> {
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent.0;
    let mut db = open_db(&workspace_dir).await?;

    if let Some(mut pending_file) = PendingFile::filter_by_file_path(from_path).first().exec(&mut workspace_db).await? {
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
            Parent::Branch(_branch_id) => todo!(),
            Parent::Commit(commit_id) => {
                if let Some(commit) = Commit::filter_by_commit_id(&commit_id).first().exec(&mut db).await? {
                    let Some(prev_root_from_commit) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &commit.root_file_id).first().exec(&mut db).await? else {
                        return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
                    };
                    let ancestry = Ancestry::get_at_path(&mut db, &prev_root_from_commit, &from_path).await?.unwrap();
                    toasty::create!(PendingFile {
                        file_path: to_path.clone(),
                        pending_file_type: PendingFileType::Renamed { renamed_file_id: ancestry.child_file_id },
                        is_dir: workspace_absolute_path(&workspace_dir, &to_path).is_dir(),
                        selected: true,
                        workspace_id: WorkspaceId::default(),
                    }).exec(&mut workspace_db).await?;
                }
            },
        }
    }

    Ok(())
}
