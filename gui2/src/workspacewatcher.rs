use std::path::PathBuf;

use common::{get_workspace, open_workspace_db, pvcserror::PVCSError, workspace::{op::{addfile::add_file, changefile::change_file, deletefile::delete_file, renamefile::rename_file}, workspace::Workspace}, workspace_db_path, workspace_relative_path, PVCS_ROOT_DIR};
use dioxus::{logger::tracing, prelude::*};
use notify::{event::{ModifyKind, RenameMode}, Config, Event, EventKind, ReadDirectoryChangesWatcher, RecommendedWatcher, RecursiveMode, Watcher};
use path_slash::PathBufExt;
use tokio::sync::mpsc::channel;

#[derive(Debug, Clone)]
pub struct WorkspaceUpdate {
    pub path: PathBuf,
}

pub fn watch(workspace_dir: PathBuf, workspace_resource: Resource<Option<Workspace>>) -> Result<ReadDirectoryChangesWatcher, PVCSError> {
    let (tx, mut rx) = channel(16);

    let watcher_workspace_dir = workspace_dir.clone();
    let mut watcher = RecommendedWatcher::new(
        move |ev: notify::Result<Event>| {
            
            let tx = tx.clone();
            let Ok(ev) = ev else { return; };
            
            // Ignore any changes in PVCS_ROOT_DIR
            for path in &ev.paths {                
                if workspace_relative_path(&watcher_workspace_dir, path).starts_with(PVCS_ROOT_DIR) {
                    return;
                }
            }

            match ev.kind {
                EventKind::Create(_) | EventKind::Modify(_) | EventKind::Remove(_) => tx.blocking_send(ev).unwrap(),
                _ => (),
            }
        },
        Config::default(),
    )?;

    spawn(async move {
        let mut in_progress_rename = None;
        while let Some(ev) = rx.recv().await {
            for path in ev.paths {
                handle_file(&workspace_dir, path, ev.kind, &mut in_progress_rename, workspace_resource).await;
            }
        }
    });

    Ok(watcher)
}

async fn handle_file(
    workspace_dir: &PathBuf,
    file_path: PathBuf,
    kind: EventKind,
    mut in_progress_rename: &mut Option<String>,
    mut workspace_resource: Resource<Option<Workspace>>,
) {
    let relative_path = String::from(file_path.to_slash_lossy());
    match kind {
        EventKind::Any => { },
        EventKind::Access(access_kind) => { },
        EventKind::Create(create_kind) => {
            let _ = add_file(workspace_dir, &file_path, relative_path).await;
            workspace_resource.restart();
        },
        EventKind::Modify(modify_kind) => {
            tracing::debug!("path: {:?} | modify kind: {:?}", file_path, modify_kind);
            match modify_kind {
                ModifyKind::Any => {
                    let _ = change_file(&workspace_dir, &file_path).await;
                    workspace_resource.restart();
                },
                ModifyKind::Name(rename_mode) => match rename_mode {
                    RenameMode::From => {
                        assert!(in_progress_rename.is_none());
                        in_progress_rename = &mut Some(relative_path);
                    },
                    RenameMode::To => {
                        let from_path = in_progress_rename.as_ref().expect("in_progress_rename has no value!");
                        let _ = rename_file(&workspace_dir, from_path, relative_path).await;
                        in_progress_rename = &mut None;
                        workspace_resource.restart();
                    },
                    _ => (),
                },
                _ => { },
            }
        },
        EventKind::Remove(_) => {
            let _ = delete_file(&workspace_dir, &file_path).await;
            workspace_resource.restart();
        },
        EventKind::Other => { },
    };
}