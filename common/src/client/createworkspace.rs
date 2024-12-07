use std::{collections::HashSet, path::PathBuf};

use native_db::{Builder, Database};
use tokio::task::JoinSet;
use url::Url;

use crate::{db::{blob::BlobId, committedfile::CommittedFile, file::FileEntry, MODELS}, localconfig::{localconfig::LocalConfig, repotype::RepoType}, new_workspace, pvcserror::PVCSError, BLOBS_DIR, DATABASE_DIR, DB_PATH, ROOT_DIR, WORKSPACE_DB_PATH};

#[derive(Debug, Clone)]
pub struct CreateWorkspaceArgs {
    pub repo: RepoType,
    pub name: String,
    pub dir: PathBuf,
}

pub async fn create_workspace(local_config: &LocalConfig, args: CreateWorkspaceArgs) -> Result<(), PVCSError> {
    let root_dir = &args.dir.join(&args.name).join(ROOT_DIR);
    let db_path =  &root_dir.join(DATABASE_DIR).join(DB_PATH);
    let workspace_path = &root_dir.join(DATABASE_DIR).join(WORKSPACE_DB_PATH);
    let blobs_dir = &root_dir.join(BLOBS_DIR);

    if db_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", &args.name)));
    }

    if workspace_path.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", &args.name)));
    }

    let token = local_config.get_session_access_token(&args.repo)?;
    let server_url = &args.repo.get_server_url(&token).await?;

    println!("Downloading...");
    let db_snapshot = reqwest::Client::new()
        .get(server_url.join("create-workspace")?)
        .bearer_auth(&token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .bytes().await?;

    tokio::fs::create_dir_all(&db_path.parent().unwrap()).await?;
    tokio::fs::write(&db_path, db_snapshot).await?;

    let db = Builder::new().open(&MODELS, db_path)?;
    download_blobs(&server_url, &token, &db, &blobs_dir).await?;
    new_workspace(&workspace_path, &args.repo)?;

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