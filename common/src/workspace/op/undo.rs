use std::{collections::HashSet, path::PathBuf};

use crate::{blobs_dir, db::{committedfile::CommittedFile, diff::add_writes, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry}, delete_file_entry, get_workspace, open_db, open_workspace_db, workspace::{activemerge::ActiveMerge, manytomany::pendingfile::{PendingFile, PendingFileType}, workspace::{Workspace, WorkspaceId}}, workspace_absolute_path, write_file_entry};

pub async fn undo(workspace_dir: PathBuf) -> Result<(), anyhow::Error>{
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let mut db = open_db(&workspace_dir).await?;
    let blobs_dir = blobs_dir(&workspace_dir);

    let workspace = get_workspace(&mut workspace_db).await?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    let (mut pending_files, kept_paths) = PendingFile::select_for_undo(workspace.pending_files().exec(&mut workspace_db).await?);
    // A ready merge is undone as a whole
    let is_merge_ready = matches!(&*workspace.active_merge, Some(ActiveMerge::MergeReady { .. }));
    if is_merge_ready && !kept_paths.is_empty() {
        return Err(anyhow::anyhow!("A merge can only be undone when all pending changes are marked to be committed"));
    }
    let folders_with_kept = kept_paths.iter().flat_map(|path| PendingFile::parent_paths(path)).collect::<HashSet<_>>();

    pending_files.sort_by(|a, b| b.path.cmp(&a.path));

    let mut undone_paths = HashSet::new();
    for pending_file in pending_files {
        let current_path = workspace_absolute_path(&workspace_dir, &pending_file.path);

        match &pending_file.pending_file_type {
            PendingFileType::Add => {
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }

                if current_path.try_exists()? {
                    delete_file_entry(current_path).await?;
                }

                for descendant in PendingFile::get_descendants(&mut workspace_db, &pending_file.path).await? {
                    descendant.delete().exec(&mut workspace_db).await?;
                }

                for (path, entry) in committed_writes(&mut db, &mut workspace_db, &working_root, &pending_file.path, None).await? {
                    write_file_entry(workspace_absolute_path(&workspace_dir, &path), blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Changed { changed_file_id } => {
                let entry = get_committed_entry(&mut db, changed_file_id).await?;
                write_file_entry(current_path, blobs_dir.clone(), entry).await?;
            },
            PendingFileType::Delete { delete_file_id } => {
                for (path, entry) in committed_writes(&mut db, &mut workspace_db, &working_root, &pending_file.path, Some(*delete_file_id)).await? {
                    if kept_paths.contains(&path) || PendingFile::parent_paths(&path).any(|parent_path| kept_paths.contains(parent_path)) { continue; }
                    write_file_entry(workspace_absolute_path(&workspace_dir, &path), blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Renamed { renamed_file_id } => {
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }
                move_back(&mut db, &workspace_dir, &pending_file.path, renamed_file_id).await?;
            },
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }
                let prev_path = move_back(&mut db, &workspace_dir, &pending_file.path, renamed_and_changed_file_id).await?;
                let entry = get_committed_entry(&mut db, renamed_and_changed_file_id).await?;
                write_file_entry(prev_path, blobs_dir.clone(), entry).await?;
            },
        }

        undone_paths.insert(pending_file.path.clone());
        pending_file.delete().exec(&mut workspace_db).await?;
    }

    if is_merge_ready {
        Workspace::update_by_workspace_id(WorkspaceId::default())
            .active_merge(Option::None)
            .exec(&mut workspace_db)
            .await?;
    }

    // A resolved conflict's pending change is what the merge commit takes, so undoing it puts the conflict back to be resolved again
    if let Some(ActiveMerge::ResolvingMerge { from_commit_id, mut conflicts, clean_files }) = workspace.active_merge.0 {
        let mut unresolved_any = false;
        for conflict in conflicts.iter_mut() {
            if conflict.resolution.is_some() && undone_paths.contains(&conflict.path) {
                conflict.resolution = None;
                unresolved_any = true;
            }
        }

        if unresolved_any {
            Workspace::update_by_workspace_id(WorkspaceId::default())
                .active_merge(toasty::Json(Some(ActiveMerge::ResolvingMerge {
                    from_commit_id,
                    conflicts,
                    clean_files,
                })))
                .exec(&mut workspace_db)
                .await?;
        }
    }

    Ok(())
}

async fn committed_writes(db: &mut dyn toasty::Executor, workspace_db: &mut dyn toasty::Executor, working_root: &Option<Ancestry>, path: &str, file_id: Option<FileId>) -> Result<Vec<(String, FileEntry)>, anyhow::Error> {
    let committed_path = PendingFile::committed_path(workspace_db, db, path).await?;
    let file_id = match working_root {
        Some(working_root) => Ancestry::get_at_path(db, working_root, &committed_path).await?.map(|ancestry| ancestry.child_file_id).or(file_id),
        None => file_id,
    };
    let Some(file_id) = file_id else { return Ok(vec![]) };

    let entry = get_committed_entry(db, &file_id).await?;
    let mut write = vec![];
    add_writes(db, &mut write, committed_path.clone(), &file_id, entry).await?;
    Ok(write.into_iter()
        .map(|(write_path, entry)| (write_path.strip_prefix(&committed_path).map_or(write_path.clone(), |rest| format!("{path}{rest}")), entry))
        .collect())
}

async fn get_committed_entry(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FileEntry, anyhow::Error> {
    let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("CommittedFile with {:?} not found", file_id));
    };
    Ok(committed_file.entry.0)
}

async fn move_back(db: &mut dyn toasty::Executor, workspace_dir: &PathBuf, path: &String, file_id: &FileId) -> Result<PathBuf, anyhow::Error> {
    let prev_path = workspace_absolute_path(workspace_dir, &PendingFile::renamed_from(db, path, file_id).await?);
    tokio::fs::rename(workspace_absolute_path(workspace_dir, path), &prev_path).await?;
    Ok(prev_path)
}
