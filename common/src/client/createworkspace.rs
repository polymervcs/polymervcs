use std::{collections::HashSet, path::PathBuf};

use bytes::Bytes;
use chrono::Utc;
use reqwest::Client;
use tokio::task::JoinSet;
use url::Url;

use crate::{db::{self, blob::BlobId, branch::BranchId, committedfile::CommittedFile, file::FileEntry, repository::RepositoryId, MODELS}, localconfig::cookiestore::cookie_store, open, pvcserror::PVCSError, workspace::{self, op::reset::reset, workspace::{Workspace, WorkspaceId}, WORKSPACE_MODELS}};

#[derive(Debug, Clone)]
pub struct CreateWorkspaceArgs {
    pub repo_url: Url,
    pub name: String,
    pub dir: PathBuf
}

pub async fn create_workspace(args: CreateWorkspaceArgs) -> Result<(), PVCSError> {
    let root_dir = &args.dir.join(&args.name);
    let db_path =  &root_dir.join("pvcs.db");
    let workspace_path = &root_dir.join("workspace.db");

    if db_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", &args.name)));
    }

    let cookie_store = cookie_store();
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store)
        .build()?;
    
    let create_workspace_url = args.repo_url.join("create-workspace").unwrap();
    
    let res = client.get(create_workspace_url.as_str())
        .send()
        .await?;

    let db_snapshot = match res.error_for_status() {
        Ok(db_snapshot) => db_snapshot.bytes().await?,
        Err(err) => { return Err(PVCSError::ReqwestError(err)); }
    };

    download_db(&client, db_snapshot, &args.repo_url, db_path).await?;
    create_workspace_db(&workspace_path, args.repo_url).await?;

    Ok(())
}

pub async fn download_db(client: &Client, db_snapshot: Bytes, repo_url: &Url, db_path: &PathBuf) -> Result<(), PVCSError> {
    tokio::fs::create_dir_all(&db_path.parent().unwrap()).await?;
    tokio::fs::write(&db_path, db_snapshot).await?;

    let blobs_dir = db_path.parent().unwrap().join("blobs");
    tokio::fs::create_dir_all(&blobs_dir).await?;

    let db = open(&db_path, &MODELS, db::createdefaults::create_defaults)?;

    let mut blob_ids = HashSet::<BlobId>::new();
    let mut join_set = JoinSet::new();
    let r = db.r_transaction()?;

    // FIXME: parallelize
    for committed_file in r.scan().primary::<CommittedFile>()?.all().filter_map(|cf| cf.ok()) {
        let FileEntry::File(file_blob_ids) = committed_file.entry else {
            continue;
        };
        
        for blob_id in file_blob_ids {
            blob_ids.insert(blob_id);
        }        
    }

    for blob_id in blob_ids {
        join_set.spawn(donwload_blob(client.clone(), blob_id, repo_url.clone(), blobs_dir.clone()));
    }

    while let Some(_) = join_set.join_next().await { }

    Ok(())  
}

async fn donwload_blob(client: Client, blob_id: BlobId, repo_url: Url, blobs_dir: PathBuf) -> Result<(), PVCSError> {
    let blob_path = blob_id.path();
            
    let blob_url = repo_url.join(blob_path.to_str().unwrap()).unwrap();
    let bytes = client.get(blob_url)
        .send().await?
        .bytes().await?;

    tokio::fs::write(blobs_dir.join(blob_path), bytes).await?;

    Ok(())
}

async fn create_workspace_db(workspace_path: &PathBuf, repository_url: Url) -> Result<(), PVCSError> {
    let workspace_db = open(workspace_path, &WORKSPACE_MODELS, workspace::createdefaults::create_defaults)?;
    
    let rw = workspace_db.rw_transaction()?;
    let root_file_id = reset(&rw, Utc::now())?;
    rw.insert(Workspace {
        workspace_id: WorkspaceId::default(),
        name: "Workspace".to_owned(),
        repository_url,
        repository_id: RepositoryId::default(),
        working_branch_id: BranchId::default(),
        working_commit_id: None,
        active_merge: None,
        root_file_id,
    })?;
    rw.commit()?;

    Ok(())
}