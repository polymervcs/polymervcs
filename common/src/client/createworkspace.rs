use std::{collections::HashSet, path::PathBuf};

use reqwest::Client;
use tokio::task::JoinSet;
use url::Url;

use crate::{db::{blob::{self, Blob, BlobId}, committedfile::CommittedFile, file::FileEntry, op::open::open, MODELS}, localconfig::cookiestore::cookie_store, vcerror::VCError};

#[derive(Debug, Clone)]
pub struct CreateWorkspaceArgs {
    pub name: String,
    pub repo_url: Url,
    pub dir: PathBuf
}

pub async fn create_workspace(args: CreateWorkspaceArgs) -> Result<(), VCError> {
    let (name, repo_url, dir) = (args.name, args.repo_url, args.dir);
    let db_path = dir.join(&name).join("vc.db");

    if db_path.try_exists()? {
        return Err(VCError::CommitError(format!("A version control repo already seems to exist at {}", &name)));
    }

    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;
    
    let db_snapshot = client.get(repo_url.as_str())
        .send()
        .await?
        .bytes()
        .await?;

    tokio::fs::create_dir_all(&dir).await?; 
    tokio::fs::write(&db_path, db_snapshot).await?;

    let blobs_dir = dir.join(&name).join("blobs");
    tokio::fs::create_dir_all(&blobs_dir).await?;

    let db = open(&db_path, &MODELS)?;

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

async fn donwload_blob(client: Client, blob_id: BlobId, repo_url: Url, blobs_dir: PathBuf) -> Result<(), VCError> {
    let blob_path = blob_id.path();
            
    let blob_url = repo_url.join(blob_path.to_str().unwrap()).unwrap();
    let bytes = client.get(blob_url)
        .send().await?
        .bytes().await?;

    tokio::fs::write(blobs_dir.join(blob_path), bytes).await?;

    Ok(())
}