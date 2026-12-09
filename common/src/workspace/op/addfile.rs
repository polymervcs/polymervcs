use std::{future::Future, path::PathBuf, pin::Pin};

use dioxus::prelude::*;

use crate::{db::manytomany::ancestry::Ancestry, get_workspace, open_db, open_workspace_db, paths::workspace_relative_path, workspace::{ignore::Ignore, manytomany::pendingfile::{PendingFile, PendingFileType}, mergedfile::MergedFile, workspace::WorkspaceId}};

pub async fn add_file(workspace_dir: &PathBuf, file_path: &PathBuf, relative_path: String) -> Result<(), anyhow::Error> {
    info!("add_file() {:?}", file_path);

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut db = open_db(workspace_dir).await?;
    let working_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;
    let mut ignore = Ignore::new(workspace_dir);
    let in_ignored_folder = ignore.in_ignored_folder(&relative_path);

    let mut tx = workspace_db.transaction().await?;
    add_file_inner(&mut tx, &mut db, workspace_dir, working_root.as_ref(), workspace.merged_files(), &mut ignore, file_path.clone(), relative_path, true, in_ignored_folder).await?;
    tx.commit().await?;

    Ok(())
}

pub(crate) fn add_file_inner<'a>(
    workspace_db: &'a mut dyn toasty::Executor,
    db: &'a mut dyn toasty::Executor,
    workspace_dir: &'a PathBuf,
    working_root: Option<&'a Ancestry>,
    merged_files: &'a [MergedFile],
    ignore: &'a mut Ignore,
    file_path: PathBuf,
    relative_path: String,
    // False under a folder that isn't in what pending changes are made on top of, since nothing under it can be either
    may_have_base: bool,
    in_ignored_folder: bool,
) -> Pin<Box<dyn Future<Output = Result<(), anyhow::Error>> + Send + 'a>> {
    Box::pin(async move {
        let pending_file = PendingFile::filter_by_path(&relative_path).first().exec(workspace_db).await?;
        let to_be_committed = pending_file.as_ref().is_none_or(|pending_file| pending_file.to_be_committed);
        let base_file_id = match may_have_base {
            true => PendingFile::base_file_id(workspace_db, db, working_root, merged_files, &relative_path).await?,
            false => None,
        };

        // Ignoring only keeps out what isn't tracked
        let is_ignored = in_ignored_folder || ignore.matches(&relative_path, file_path.is_dir());
        let is_tracked = base_file_id.is_some() || pending_file.as_ref().is_some_and(|pending_file| !matches!(pending_file.pending_file_type, PendingFileType::Add));
        if is_ignored && !is_tracked { return Ok(()); }

        // Editors often save by replacing the file, or by deleting it and writing it again, so a file that was already there is changed rather than added
        let pending_file_type = match (pending_file.map(|pending_file| pending_file.pending_file_type), base_file_id) {
            _ if file_path.is_dir() => PendingFileType::Add,
            (Some(PendingFileType::Changed { .. } | PendingFileType::RenamedAndChanged { .. }), _) => return Ok(()),
            (Some(PendingFileType::Renamed { renamed_file_id }), _) => PendingFileType::RenamedAndChanged { renamed_and_changed_file_id: renamed_file_id },
            (_, Some(changed_file_id)) => PendingFileType::Changed { changed_file_id },
            _ => PendingFileType::Add,
        };

        PendingFile::upsert_by_path(relative_path.clone())
            .pending_file_type(pending_file_type)
            .is_dir(file_path.is_dir())
            .to_be_committed(to_be_committed)
            .workspace_id(WorkspaceId::default())
            .exec(workspace_db)
            .await?;

        if file_path.is_dir() {
            for entry in std::fs::read_dir(&file_path)? {
                let entry = entry?;
                let child_relative_path = workspace_relative_path(workspace_dir, &entry.path())?.to_str().unwrap().to_string();
                add_file_inner(workspace_db, db, workspace_dir, working_root, merged_files, ignore, entry.path(), child_relative_path, base_file_id.is_some(), is_ignored).await?;
            }
        }

        Ok(())
    })
}
