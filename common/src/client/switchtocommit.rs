use std::{collections::HashMap, path::PathBuf};

use tokio::task::JoinSet;

use crate::{blobs_dir, client::refresh::ensure_fresh_session, db::{commit::{Commit, CommitId}, committedfile::CommittedFile, diff::find_diffs, file::FileId, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, delete_file_entry, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::{manytomany::pendingfile::PendingFile, op::shouldupdatedb::open_and_update_db, workspace::{Workspace, WorkspaceId}}, workspace_absolute_path, write_file_entry};

// Callers (e.g. the GUI) downcast on this to show a specific message instead of a generic error.
#[derive(Debug)]
pub struct SwitchHasPendingChangesError;

impl std::fmt::Display for SwitchHasPendingChangesError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Cannot switch while the workspace has pending changes")
    }
}

impl std::error::Error for SwitchHasPendingChangesError {}

pub async fn switch_to_commit(local_config: &mut LocalConfig, workspace_dir: &PathBuf, to_commit_id: &CommitId) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;

    if PendingFile::has_any(&mut workspace_db).await? {
        return Err(SwitchHasPendingChangesError.into());
    };

    let bearer_token = ensure_fresh_session(local_config, &workspace.server_url).await?.access_token;
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    let Some(to_commit) = Commit::filter_by_commit_id(to_commit_id).first().exec(&mut db).await? else {
        return Err(anyhow::anyhow!("Commit with {:?} not found", &to_commit_id));
    };
    let Some(to_ancestry) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &to_commit.root_file_id).first().exec(&mut db).await? else {
        return Err(anyhow::anyhow!("Ancestry with {:?} not found", &to_commit.root_file_id));
    };
    let to_path = to_ancestry.file_path().exec(&mut db).await?;

    let (from_commit, from_ancestry, from_path) = match workspace.working_parent.0 {
        Parent::Branch(_branch_id) => todo!(),
        Parent::Commit(from_commit_id) => {
            let Some(from_commit) = Commit::filter_by_commit_id(&from_commit_id).first().exec(&mut db).await? else {
                return Err(anyhow::anyhow!("Ancestry with {:?} not found", &to_commit.root_file_id));
            };
            let Some(from_ancestry) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &from_commit.root_file_id).first().exec(&mut db).await? else {
                return Err(anyhow::anyhow!("Ancestry with {:?} not found", &from_commit.root_file_id));
            };
            let from_path = from_ancestry.file_path().exec(&mut db).await?;

            (from_commit, from_ancestry, from_path)
        },
    };

    println!(" ");
    println!(" ");
    println!(" ");
    println!("from_commit_id: {}", &from_commit.commit_id.0);
    println!("to_commit_id: {}", &to_commit.commit_id.0);
    println!("from_path: {}", &from_path.file_path);
    println!("to_path: {}", &to_path.file_path);

    let mut create = vec![];
    let mut delete = vec![];
    let mut change = vec![];
    find_diffs(&mut db, &mut create, &mut delete, &mut change, &from_ancestry, &to_ancestry).await?;

    println!("create: {:?}", create);
    println!("delete: {:?}", delete);
    println!("change: {:?}", change);

    // Delete all created files and delete changed files
    {
        let mut join_set = JoinSet::new();
        for (_commited_file, path) in delete {
            let path = path.clone();
            let workspace_dir = workspace_dir.clone();
            join_set.spawn(async move {
                let absolute_path = workspace_absolute_path(&workspace_dir, &path);
                println!("Deleting {:?}", absolute_path);
                if let Err(err) = delete_file_entry(absolute_path).await {
                    println!("{:?}", err);
                }
            });
        }
        for (_, path) in &change {
            let path = path.clone();
            let workspace_dir = workspace_dir.clone();
            join_set.spawn(async move {
                let absolute_path = workspace_absolute_path(&workspace_dir, &path);
                println!("Deleting {:?}", absolute_path);
                if let Err(err) = delete_file_entry(absolute_path).await {
                    println!("{:?}", err);
                }
            });
        }
        join_set.join_all().await;
    }

    // Re-add deleted files
    {
        let mut file_entries: HashMap<String, CommittedFile> = HashMap::new();
        for (commited_file, path) in &change
        {
            file_entries.insert(path.clone(), commited_file.clone());
            let mut ancestries = vec![];
            Ancestry::get_decendents(&mut db, &commited_file.file_id, &mut ancestries, true).await?;
            for ancestry in ancestries {
                let committed_file = ancestry.committed_file().exec(&mut db).await?;
                let path = ancestry.file_path().exec(&mut db).await?;
                file_entries.insert(path.file_path, committed_file);
            }
        }

        let mut join_set = JoinSet::<Result<(), anyhow::Error>>::new();
        for (path, committed_file) in file_entries {
            let path = path.clone();
            let workspace_dir = workspace_dir.clone();
            join_set.spawn(async move {
                write_file_entry(
                    workspace_absolute_path(&workspace_dir, &path),
                    blobs_dir(&workspace_dir),
                    committed_file.entry.0,
                ).await
            });
        }
        join_set.join_all().await;
    }

    Workspace::update_by_workspace_id(WorkspaceId::default())
        .working_parent(Parent::Commit(to_commit_id.clone()))
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}
