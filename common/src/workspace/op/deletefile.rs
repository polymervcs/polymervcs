use std::{collections::BTreeMap, path::Path};

use crate::{db::{file::FileId, manytomany::ancestry::Ancestry, workspaceid::WorkspaceId}, get_workspace, open_db, open_workspace_db, paths::{RepoPath, workspace_repo_path}, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedFileType, MergedPath}}};

pub async fn delete_file(workspace_dir: &Path, file_path: &Path) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let path = workspace_repo_path(workspace_dir, file_path)?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    let mut tx = workspace_db.transaction().await?;

    let mut pending_files = PendingFile::get_descendants(&mut tx, &path).await?;
    pending_files.extend(PendingFile::filter_by_path(&path).first().exec(&mut tx).await?);
    let renames = PendingFile::renames(&pending_files);

    let mut deleted = BTreeMap::from([(path.clone(), true)]);
    let folder_to_be_committed = pending_files.iter().find(|pending_file| pending_file.path == path).is_none_or(|pending_file| pending_file.to_be_committed);
    for pending_file in pending_files {
        deleted.insert(pending_file.path.clone(), pending_file.to_be_committed);
        pending_file.delete().exec(&mut tx).await?;
    }

    if let Some(working_root) = &working_root {
        // Each folder's committed contents are deleted with it, after what was pending there, which keeps whether it's to be committed
        let mut deleted_folders = vec![];
        for (deleted_path, to_be_committed) in deleted {
            let deleted_path = PendingFile::unrename(&mut db, &deleted_path, &renames).await?;
            let (delete_file_id, is_dir) = match MergedFile::get(workspace.merged_files(), &deleted_path) {
                MergedPath::Merged(MergedFile { merged_file_type: MergedFileType::Delete { .. }, .. }) | MergedPath::InDeletedFolder => continue,
                MergedPath::Merged(MergedFile { merged_file_type, .. }) => (merged_file_type.file_id(), merged_file_type.is_dir()),
                MergedPath::Unmerged => {
                    let committed_path = PendingFile::committed_path(&mut tx, &mut db, &deleted_path).await?;
                    let Some(ancestry) = Ancestry::get_at_path(&mut db, working_root, &committed_path).await? else { continue; };
                    let is_dir = ancestry.committed_file().exec(&mut db).await?.entry.0.is_dir();
                    if is_dir { deleted_folders.push((deleted_path.clone(), committed_path, ancestry.child_file_id, to_be_committed)); }
                    (ancestry.child_file_id, is_dir)
                },
            };
            create_delete(&mut tx, workspace.workspace_id, deleted_path, delete_file_id, is_dir, to_be_committed).await?;
        }

        for (deleted_path, committed_path, folder_file_id, to_be_committed) in deleted_folders {
            let mut decendents = vec![];
            Ancestry::get_decendents(&mut db, &folder_file_id, &mut decendents).await?;
            for ancestry in decendents {
                let decendent_committed_path = ancestry.committed_file().exec(&mut db).await?.path;
                if !decendent_committed_path.is_under(&committed_path) {
                    return Err(anyhow::anyhow!("{decendent_committed_path} is in {committed_path}, but its path doesn't start with it"));
                }
                let decendent_path = decendent_committed_path.moved(&committed_path, &deleted_path);
                // Merged paths are left to the merge
                if !matches!(MergedFile::get(workspace.merged_files(), &decendent_path), MergedPath::Unmerged) { continue; }
                let is_dir = ancestry.committed_file().exec(&mut db).await?.entry.0.is_dir();
                create_delete(&mut tx, workspace.workspace_id, decendent_path, ancestry.child_file_id, is_dir, to_be_committed).await?;
            }
        }

        // And what the merge wrote in it, which is there as committed is, after what was pending there. What the merge
        // deleted is gone already.
        for merged_file in workspace.merged_files() {
            let Some(entry) = merged_file.entry() else { continue; };
            if !merged_file.path.is_under(&path) { continue; }
            create_delete(&mut tx, workspace.workspace_id, merged_file.path.clone(), merged_file.merged_file_type.file_id(), entry.is_dir(), folder_to_be_committed).await?;
        }
    }

    tx.commit().await?;

    Ok(())
}

async fn create_delete(tx: &mut dyn toasty::Executor, workspace_id: WorkspaceId, path: RepoPath, delete_file_id: FileId, is_dir: bool, to_be_committed: bool) -> Result<(), anyhow::Error> {
    if PendingFile::filter_by_path(&path).first().exec(tx).await?.is_some() { return Ok(()); }

    toasty::create!(PendingFile {
        path,
        pending_file_type: PendingFileType::Delete { delete_file_id },
        is_dir,
        to_be_committed,
        workspace_id,
    }).exec(tx).await?;

    Ok(())
}
