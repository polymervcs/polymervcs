use std::path::{Path, PathBuf};

use crate::{db::{commit::Commit, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, get_workspace, open_db, open_workspace_db, paths::workspace_relative_slash_path, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::MergedFile, workspace::WorkspaceId}};

pub async fn change_file(workspace_dir: &PathBuf, file_path: &Path) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let path = workspace_relative_slash_path(workspace_dir, file_path)?;

    match &workspace.working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(&mut db).await? {
                let Some(prev_root_from_branch) = Ancestry::filter_by_parent_file_id_and_child_file_id(FileId::default(), parent_commit.root_file_id).first().exec(&mut db).await? else {
                    return Err(anyhow::anyhow!("Ancestry {:?} does not exist", parent_commit.root_file_id));
                };
                create_pending_file(&mut db, &mut workspace_db, workspace.merged_files(), file_path, &prev_root_from_branch, path).await?;
            }
        },
        Parent::Commit(commit_id) => {
            if let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await? {
                let Some(prev_root_from_commit) = Ancestry::filter_by_parent_file_id_and_child_file_id(FileId::default(), commit.root_file_id).first().exec(&mut db).await? else {
                    return Err(anyhow::anyhow!("Ancestry {:?} does not exist", commit.root_file_id));
                };
                create_pending_file(&mut db, &mut workspace_db, workspace.merged_files(), file_path, &prev_root_from_commit, path).await?;
            }
        },
    }

    // Path should have already been deleted on disk
    Ok(())
}

async fn create_pending_file(db: &mut dyn toasty::Executor, workspace_db: &mut dyn toasty::Executor, merged_files: &[MergedFile], file_path: &Path, root: &Ancestry, path: String) -> Result<(), anyhow::Error> {
    if let Some(mut pending_file) = PendingFile::filter_by_path(&path).first().exec(workspace_db).await? {
        if let PendingFileType::Renamed { renamed_file_id } = pending_file.pending_file_type && !pending_file.is_dir {
            pending_file.update()
                .pending_file_type(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id })
                .exec(workspace_db).await?;
        }
        return Ok(());
    }

    let Some(changed_file_id) = PendingFile::base_file_id(workspace_db, db, Some(root), merged_files, &path).await? else { return Ok(()) };
    if file_path.is_dir() && PendingFile::base_is_dir(db, merged_files, &path, changed_file_id).await? { return Ok(()); }

    toasty::create!(PendingFile {
        path,
        pending_file_type: PendingFileType::Changed { changed_file_id },
        is_dir: file_path.is_dir(),
        to_be_committed: true,
        workspace_id: WorkspaceId::default(),
    }).exec(workspace_db).await?;

    Ok(())
}
