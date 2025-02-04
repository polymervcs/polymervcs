use std::{collections::HashSet, path::PathBuf};

use futures_util::StreamExt;
use native_db::{Builder, Database};
use tokio::{fs::File, io::AsyncWriteExt, task::JoinSet};
use url::Url;

use crate::{db::{blob::BlobId, committedfile::CommittedFile, file::FileEntry, user::UserId, MODELS}, new_workspace, pvcserror::PVCSError, BLOBS_DIR, DATABASE_DIR, DB_PATH, PVCS_ROOT_DIR, WORKSPACE_DB_PATH};

pub async fn create_workspace(session_token: &String, repo_url: &Url, user_id: &UserId, name: &String, dir: &PathBuf,) -> Result<(), PVCSError> {
    let workspace_dir = dir.join(name);
    let pvcs_dir = &workspace_dir.join(PVCS_ROOT_DIR);
    let db_dir = &pvcs_dir.join(DATABASE_DIR);
    let db_path =  &db_dir.join(DB_PATH);
    let workspace_db_path = &db_dir.join(WORKSPACE_DB_PATH);
    let blobs_dir = &pvcs_dir.join(BLOBS_DIR);

    if db_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    if workspace_db_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    println!("Downloading Db");
    tokio::fs::create_dir_all(db_dir).await?;
    let mut db_file = File::create(db_path).await?;
    let mut db_stream = reqwest::Client::new()
        .get(repo_url.join("db")?)
        .bearer_auth(session_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .bytes_stream();
        
    while let Some(chunk_result) = db_stream.next().await {
        let chunk = chunk_result?;
        db_file.write_all(&chunk).await?;
    }
    db_file.flush().await?;
    println!("Download Db Complete");    

    //let db = Builder::new().open(&MODELS, db_path)?;
    //download_blobs(repo_url, session_token, &db, blobs_dir).await?;
    new_workspace(workspace_db_path, user_id, repo_url)?;

    Ok(())
}

pub async fn download_blobs<'a>(server_url: &Url, bearer_token: &String, db: &Database<'a>, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    tokio::fs::create_dir_all(&blobs_dir).await?;

    let mut blob_ids = HashSet::<BlobId>::new();
    let mut join_set = JoinSet::new();
    let r = db.r_transaction()?;

    // FIXME: parallelize
    for committed_file in r.scan().primary::<CommittedFile>()?.all()?.filter_map(|cf| cf.ok()) {
        let FileEntry::File(file_blob_ids) = committed_file.entry else {
            continue;
        };
        
        for blob_id in file_blob_ids {
            blob_ids.insert(blob_id);
        }        
    }

    for blob_id in blob_ids {
        join_set.spawn(donwload_blob(server_url.clone(), bearer_token.clone(), blob_id, blobs_dir.clone()));
    }

    while let Some(_) = join_set.join_next().await { }

    Ok(())  
}

async fn donwload_blob(server_url: Url, bearer_token: String, blob_id: BlobId, blobs_dir: PathBuf) -> Result<(), PVCSError> {
    let blob_path = blob_id.path();
    let blob_url = server_url.join(blob_path.to_str().unwrap())?;
    let bytes = reqwest::Client::new()
        .get(blob_url)
        .bearer_auth(bearer_token)
        .send().await?
        .bytes().await?;

    tokio::fs::write(blobs_dir.join(blob_path), bytes).await?;

    Ok(())
}