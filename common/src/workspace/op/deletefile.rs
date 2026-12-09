use std::{collections::BTreeMap, path::{Path, PathBuf}};

use crate::{db::manytomany::ancestry::Ancestry, get_workspace, open_db, open_workspace_db, paths::workspace_relative_path, workspace::{manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedPath}, workspace::WorkspaceId}};

pub async fn delete_file(workspace_dir: &PathBuf, file_path: &Path) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;

    let path = workspace_relative_path(workspace_dir, file_path)?.to_str().unwrap().to_string();
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    let mut tx = workspace_db.transaction().await?;

    let mut pending_files = PendingFile::get_descendants(&mut tx, &path).await?;
    pending_files.extend(PendingFile::filter_by_path(&path).first().exec(&mut tx).await?);
    let renames = PendingFile::renames(&pending_files);

    let mut deleted = BTreeMap::from([(path.clone(), true)]);
    for pending_file in pending_files {
        deleted.insert(pending_file.path.clone(), pending_file.to_be_committed);
        pending_file.delete().exec(&mut tx).await?;
    }

    if let Some(working_root) = &working_root {
        for (deleted_path, to_be_committed) in deleted {
            let deleted_path = PendingFile::unrename(&mut db, &deleted_path, &renames).await?;
            let (delete_file_id, is_dir) = match MergedFile::get(workspace.merged_files(), &deleted_path) {
                MergedPath::Merged(MergedFile { merged_file_type, entry: Some(entry), .. }) => (merged_file_type.file_id(), entry.is_dir()),
                MergedPath::Merged(_) | MergedPath::InDeletedFolder => continue,
                MergedPath::Unmerged => {
                    let committed_path = PendingFile::committed_path(&mut tx, &mut db, &deleted_path).await?;
                    let Some(ancestry) = Ancestry::get_at_path(&mut db, working_root, &committed_path).await? else { continue; };
                    (ancestry.child_file_id, ancestry.committed_file().exec(&mut db).await?.entry.0.is_dir())
                },
            };

            if PendingFile::filter_by_path(&deleted_path).first().exec(&mut tx).await?.is_some() { continue; }

            toasty::create!(PendingFile {
                path: deleted_path,
                pending_file_type: PendingFileType::Delete { delete_file_id },
                is_dir,
                to_be_committed,
                workspace_id: WorkspaceId::default(),
            }).exec(&mut tx).await?;
        }
    }

    tx.commit().await?;

    Ok(())
}
