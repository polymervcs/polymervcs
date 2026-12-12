use std::path::{Path, PathBuf};

use dioxus::prelude::*;
use path_slash::PathBufExt;

use crate::{db::manytomany::ancestry::Ancestry, get_workspace, open_db, open_workspace_db, paths::{workspace_absolute_path, workspace_relative_path, workspace_relative_pending_path}, workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::MergedFile, op::deletefile::delete_file, workspace::WorkspaceId}};

pub async fn add_file(workspace_dir: &PathBuf, file_path: &PathBuf, relative_path: String) -> Result<(), anyhow::Error> {
    info!("add_file() {:?}", file_path);

    // A name that isn't valid UTF-8, or that no commit can have, can't be pending, so it's an error unless it's
    // ignored. It's checked on the file's own path, as `relative_path` may be another: the GUI's watcher gives a lossy
    // one for a name that isn't valid UTF-8.
    if let Ok(relative) = workspace_relative_path(workspace_dir, file_path) && let Err(err) = workspace_relative_pending_path(workspace_dir, file_path) {
        let mut ignore = Ignore::new(workspace_dir);
        if ignore.is_ignored(&relative.to_slash_lossy(), file_path.is_dir()) { return Ok(()); }
        return Err(err);
    }

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let mut db = open_db(workspace_dir).await?;
    for pending_file in get_workspace(&mut workspace_db).await?.pending_files().exec(&mut workspace_db).await? {
        let (PendingFileType::Renamed { renamed_file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id }) = pending_file.pending_file_type else { continue; };
        if PendingFile::renamed_from(&mut db, &pending_file.path, &renamed_file_id).await? != relative_path { continue; }

        let renamed_path = workspace_absolute_path(workspace_dir, &pending_file.path);
        delete_file(workspace_dir, &renamed_path).await?;
        set_to_be_committed(&mut workspace_db, &relative_path, true).await?;
        add_file_at(workspace_dir, &renamed_path, pending_file.path.clone()).await?;
        set_to_be_committed(&mut workspace_db, &pending_file.path, pending_file.to_be_committed).await?;
    }

    add_file_at(workspace_dir, file_path, relative_path).await
}

async fn set_to_be_committed(workspace_db: &mut toasty::Db, path: &str, to_be_committed: bool) -> Result<(), anyhow::Error> {
    if let Some(mut pending_file) = PendingFile::filter_by_path(path).first().exec(workspace_db).await? {
        pending_file.update().to_be_committed(to_be_committed).exec(workspace_db).await?;
    }
    Ok(())
}

async fn add_file_at(workspace_dir: &PathBuf, file_path: &Path, relative_path: String) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;
    let mut ignore = Ignore::new(workspace_dir);
    let in_ignored_folder = ignore.in_ignored_folder(&relative_path);

    let mut tx = workspace_db.transaction().await?;
    add_file_inner(&mut tx, &mut db, workspace_dir, working_root.as_ref(), workspace.merged_files(), &mut ignore, file_path.to_path_buf(), relative_path, true, in_ignored_folder).await?;
    tx.commit().await?;

    Ok(())
}

pub(crate) async fn add_file_inner(
    workspace_db: &mut dyn toasty::Executor,
    db: &mut dyn toasty::Executor,
    workspace_dir: &PathBuf,
    working_root: Option<&Ancestry>,
    merged_files: &[MergedFile],
    ignore: &mut Ignore,
    file_path: PathBuf,
    relative_path: String,
    // False under a folder that isn't in what pending changes are made on top of, since nothing under it can be either
    may_have_base: bool,
    in_ignored_folder: bool,
) -> Result<(), anyhow::Error> {
    // A list rather than recursion, so a deep folder can't run out of stack
    let mut to_add = vec![(file_path, relative_path, may_have_base, in_ignored_folder)];
    while let Some((file_path, relative_path, may_have_base, in_ignored_folder)) = to_add.pop() {
        let is_dir = file_path.is_dir();
        let pending_file = PendingFile::filter_by_path(&relative_path).first().exec(workspace_db).await?;
        let to_be_committed = pending_file.as_ref().is_none_or(|pending_file| pending_file.to_be_committed);
        let base_file_id = match (pending_file.as_ref().map(|pending_file| &pending_file.pending_file_type), may_have_base) {
            (Some(PendingFileType::Renamed { renamed_file_id: file_id } | PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: file_id }), _) => Some(*file_id),
            (_, true) => PendingFile::base_file_id(workspace_db, db, working_root, merged_files, &relative_path).await?,
            (_, false) => None,
        };

        // Ignoring only keeps out what isn't tracked
        let is_ignored = in_ignored_folder || ignore.matches(&relative_path, is_dir);
        let is_tracked = base_file_id.is_some() || pending_file.as_ref().is_some_and(|pending_file| !matches!(pending_file.pending_file_type, PendingFileType::Add));
        if is_ignored && !is_tracked { continue; }

        let pending_file_type = match (pending_file.as_ref().map(|pending_file| &pending_file.pending_file_type), base_file_id) {
            // A folder is only changed by being made from a file; what's in it is added on its own
            (Some(PendingFileType::Changed { .. } | PendingFileType::Renamed { .. } | PendingFileType::RenamedAndChanged { .. }), _) if is_dir => None,
            (_, Some(base_file_id)) if is_dir => match PendingFile::base_is_dir(db, merged_files, &relative_path, base_file_id).await? {
                true => {
                    // A folder that was deleted (or never went) is back as it was
                    if let Some(pending_file) = pending_file { pending_file.delete().exec(workspace_db).await?; }
                    None
                },
                false => Some(PendingFileType::Changed { changed_file_id: base_file_id }),
            },
            _ if is_dir => Some(PendingFileType::Add),
            // Editors often save by replacing the file, or by deleting it and writing it again, so a file that was already there is changed rather than added
            (Some(PendingFileType::Changed { .. } | PendingFileType::RenamedAndChanged { .. }), _) => continue,
            (Some(PendingFileType::Renamed { renamed_file_id }), _) => Some(PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: *renamed_file_id }),
            (_, Some(changed_file_id)) => Some(PendingFileType::Changed { changed_file_id }),
            _ => Some(PendingFileType::Add),
        };

        if let Some(pending_file_type) = pending_file_type {
            PendingFile::upsert_by_path(relative_path.clone())
                .pending_file_type(pending_file_type)
                .is_dir(is_dir)
                .to_be_committed(to_be_committed)
                .workspace_id(WorkspaceId::default())
                .exec(workspace_db)
                .await?;
        }

        if is_dir {
            for entry in std::fs::read_dir(&file_path)? {
                let entry = entry?;
                // A name that isn't valid UTF-8, or that no commit can have, can't be pending, so it's an error unless
                // it's ignored
                let child_relative_path = match workspace_relative_pending_path(workspace_dir, &entry.path()) {
                    Ok(child_relative_path) => child_relative_path,
                    Err(_) if is_ignored || ignore.matches(&workspace_relative_path(workspace_dir, &entry.path())?.to_slash_lossy(), entry.path().is_dir()) => continue,
                    Err(err) => return Err(err),
                };
                to_add.push((entry.path(), child_relative_path, base_file_id.is_some(), is_ignored));
            }
        }
    }

    Ok(())
}
