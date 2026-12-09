use std::{collections::HashSet, path::{Path, PathBuf}};

use crate::{db::{committedfile::CommittedFile, diff::add_writes, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry}, get_workspace, open_db, open_workspace_db, paths::{blobs_dir, delete_file_entry, delete_file_entry_except_ignored, workspace_absolute_path, write_file_entry}, workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::{MergedFile, MergedFileType, MergedPath}, op::refreshignored::{ignore_rules_folder, refresh_ignored_folders}}};

pub async fn undo(workspace_dir: PathBuf) -> Result<(), anyhow::Error>{
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let mut db = open_db(&workspace_dir).await?;
    let blobs_dir = blobs_dir(&workspace_dir);

    let workspace = get_workspace(&mut workspace_db).await?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

    let (mut pending_files, kept_paths) = PendingFile::select_for_undo(workspace.pending_files().exec(&mut workspace_db).await?);
    let merged_files = workspace.merged_files();
    let folders_with_kept = kept_paths.iter().flat_map(|path| PendingFile::parent_paths(path)).collect::<HashSet<_>>();

    pending_files.sort_by(|a, b| b.path.cmp(&a.path));

    let mut ignore = Ignore::new(&workspace_dir);
    let mut ignore_rules_folders = vec![];
    for pending_file in pending_files {
        ignore_rules_folders.extend(ignore_rules_folder(&pending_file.path));
        let current_path = workspace_absolute_path(&workspace_dir, &pending_file.path);
        let merged_path = MergedFile::get(merged_files, &pending_file.path);

        match &pending_file.pending_file_type {
            PendingFileType::Add => {
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }

                // Ignored files were never pending, so they stay
                if current_path.try_exists()? {
                    delete_file_entry_except_ignored(&workspace_dir, &mut ignore, &pending_file.path)?;
                }

                for descendant in PendingFile::get_descendants(&mut workspace_db, &pending_file.path).await? {
                    descendant.delete().exec(&mut workspace_db).await?;
                }

                for (path, entry) in base_writes(&mut db, &mut workspace_db, &working_root, merged_files, &pending_file.path, None).await? {
                    let absolute_path = workspace_absolute_path(&workspace_dir, &path);
                    if absolute_path.is_dir() && !entry.is_dir() {
                        delete_file_entry(absolute_path.clone()).await?;
                    }
                    write_file_entry(absolute_path, blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Changed { changed_file_id } => {
                let entry = match merged_path {
                    MergedPath::Merged(MergedFile { entry: Some(entry), .. }) => entry.clone(),
                    _ => get_committed_entry(&mut db, changed_file_id).await?,
                };
                write_file_entry(current_path, blobs_dir.clone(), entry).await?;
            },
            PendingFileType::Delete { delete_file_id } => {
                for (path, entry) in base_writes(&mut db, &mut workspace_db, &working_root, merged_files, &pending_file.path, Some(*delete_file_id)).await? {
                    if kept_paths.contains(&path) || PendingFile::parent_paths(&path).any(|parent_path| kept_paths.contains(parent_path)) { continue; }
                    write_file_entry(workspace_absolute_path(&workspace_dir, &path), blobs_dir.clone(), entry).await?;
                }
            },
            PendingFileType::Renamed { renamed_file_id } => {
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }
                ignore_rules_folders.extend(ignore_rules_folder(&PendingFile::renamed_from(&mut db, &pending_file.path, renamed_file_id).await?));
                move_back(&mut db, &workspace_dir, &pending_file.path, renamed_file_id).await?;
            },
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                if folders_with_kept.contains(pending_file.path.as_str()) { continue; }
                ignore_rules_folders.extend(ignore_rules_folder(&PendingFile::renamed_from(&mut db, &pending_file.path, renamed_and_changed_file_id).await?));
                let prev_path = move_back(&mut db, &workspace_dir, &pending_file.path, renamed_and_changed_file_id).await?;
                let entry = get_committed_entry(&mut db, renamed_and_changed_file_id).await?;
                write_file_entry(prev_path, blobs_dir.clone(), entry).await?;
            },
        }

        pending_file.delete().exec(&mut workspace_db).await?;
    }

    refresh_ignored_folders(&workspace_dir, ignore_rules_folders).await?;

    Ok(())
}

async fn base_writes(db: &mut dyn toasty::Executor, workspace_db: &mut dyn toasty::Executor, working_root: &Option<Ancestry>, merged_files: &[MergedFile], path: &str, file_id: Option<FileId>) -> Result<Vec<(String, FileEntry)>, anyhow::Error> {
    let mut write = vec![];
    if !matches!(MergedFile::get(merged_files, path), MergedPath::Merged(MergedFile { merged_file_type: MergedFileType::Add { .. }, .. })) {
        let committed_path = PendingFile::committed_path(workspace_db, db, path).await?;
        let file_id = match working_root {
            Some(working_root) => Ancestry::get_at_path(db, working_root, &committed_path).await?.map(|ancestry| ancestry.child_file_id).or(file_id),
            None => file_id,
        };
        if let Some(file_id) = file_id {
            let entry = get_committed_entry(db, &file_id).await?;
            add_writes(db, &mut write, committed_path.clone(), &file_id, entry).await?;
            write = write.into_iter()
                .map(|(write_path, entry)| (write_path.strip_prefix(&committed_path).map_or(write_path.clone(), |rest| format!("{path}{rest}")), entry))
                .collect();
        }
    }

    write.retain(|(write_path, _)| matches!(MergedFile::get(merged_files, write_path), MergedPath::Unmerged));
    write.extend(MergedFile::writes_under(merged_files, path));
    Ok(write)
}

async fn get_committed_entry(db: &mut dyn toasty::Executor, file_id: &FileId) -> Result<FileEntry, anyhow::Error> {
    let Some(committed_file) = CommittedFile::filter_by_file_id(file_id).first().exec(db).await? else {
        return Err(anyhow::anyhow!("CommittedFile with {:?} not found", file_id));
    };
    Ok(committed_file.entry.0)
}

async fn move_back(db: &mut dyn toasty::Executor, workspace_dir: &Path, path: &String, file_id: &FileId) -> Result<PathBuf, anyhow::Error> {
    let prev_path = workspace_absolute_path(workspace_dir, &PendingFile::renamed_from(db, path, file_id).await?);
    tokio::fs::rename(workspace_absolute_path(workspace_dir, path), &prev_path).await?;
    Ok(prev_path)
}
