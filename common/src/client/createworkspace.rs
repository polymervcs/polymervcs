use std::{collections::HashSet, path::PathBuf};

use native_db::{Builder, Database};
use reqwest::Client;
use tokio::task::JoinSet;
use url::Url;

use crate::{db::{blob::BlobId, committedfile::CommittedFile, file::FileEntry, MODELS}, localconfig::cookiestore::cookie_store, new_workspace, pvcserror::PVCSError, BLOBS_DIR, DB_PATH, ROOT_DIR, WORKSPACE_DB_PATH};

#[derive(Debug, Clone)]
pub struct CreateWorkspaceArgs {
    pub repo_url: Url,
    pub name: String,
    pub dir: PathBuf
}

pub async fn create_workspace(args: CreateWorkspaceArgs) -> Result<(), PVCSError> {
    let root_dir = &args.dir.join(&args.name).join(ROOT_DIR);
    let db_path =  &root_dir.join(DB_PATH);
    let workspace_path = &root_dir.join(WORKSPACE_DB_PATH);
    let blobs_dir = &root_dir.join(BLOBS_DIR);

    if db_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", &args.name)));
    }

    if workspace_path.try_exists()? {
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

    tokio::fs::create_dir_all(&db_path.parent().unwrap()).await?;
    tokio::fs::write(&db_path, db_snapshot).await?;

    let db = Builder::new().open(&MODELS, db_path)?;
    download_blobs(&client, &create_workspace_url, &db, &blobs_dir).await?;
    new_workspace(&workspace_path, &args.repo_url)?;

    Ok(())
}

pub async fn download_blobs<'a>(client: &Client, repo_url: &Url, db: &Database<'a>, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    tokio::fs::create_dir_all(&blobs_dir).await?;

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