use std::{collections::HashSet, path::PathBuf};

use futures_util::StreamExt;
use tokio::{fs::File, io::AsyncWriteExt, task::JoinSet};
use url::Url;

use crate::{blobs_dir, db::{blob::BlobId, committedfile::CommittedFile, file::FileEntry, user::UserId}, db_path, new_workspace, open_db, pvcserror::PVCSError, workspace_db_path, BLOBS_DIR};

pub async fn create_workspace(session_token: &String, repo_url: &Url, user_id: &UserId, name: &String, dir: &PathBuf,) -> Result<(), PVCSError> {
    let workspace_dir = dir.join(name);
    let db_path = db_path(&workspace_dir);
    let workspace_db_path =  workspace_db_path(&workspace_dir);
    let blobs_dir = blobs_dir(&workspace_dir);

    if db_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    if workspace_db_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    tokio::fs::create_dir_all(db_path.parent().unwrap()).await?;
    println!("Downloading Db");
    let mut db_file = File::create(&db_path).await?;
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

    println!("Downloading Blobs");
    tokio::fs::create_dir_all(&blobs_dir).await?;
    download_blobs(repo_url, session_token, &db_path, &blobs_dir).await?;
    println!("Download Blobs Complete");
    
    new_workspace(&db_path, &workspace_db_path, user_id, repo_url)?;

    Ok(())
}

pub async fn download_blobs<'a>(server_url: &Url, bearer_token: &String, db_path: &PathBuf, blobs_dir: &PathBuf) -> Result<(), PVCSError> {
    let mut blob_ids = HashSet::<BlobId>::new();
    let mut join_set = JoinSet::new();
    let db = open_db(db_path)?;
    let db_r = db.r_transaction()?;

    // FIXME: parallelize
    for committed_file in db_r.scan().primary::<CommittedFile>()?.all()?.filter_map(|cf| cf.ok()) {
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
    let blob_url = server_url.join(BLOBS_DIR)?.join(blob_path.to_str().unwrap())?;
    let bytes = reqwest::Client::new()
        .get(blob_url)
        .bearer_auth(bearer_token)
        .send().await?
        .bytes().await?;

    let full_path = blobs_dir.join(blob_path);
    println!("Creating {:?}", &full_path);
    tokio::fs::create_dir_all(full_path.parent().unwrap()).await?;
    let mut blob = tokio::fs::File::create(full_path).await?;
    blob.write(&bytes).await?;    
        
    Ok(())
}