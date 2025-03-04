use std::{collections::{HashMap, HashSet}, path::PathBuf};

use futures_util::StreamExt;
use relative_path::RelativePathBuf;
use tokio::{fs::File, io::AsyncWriteExt, task::JoinSet};
use url::Url;

use crate::{db::{blob::BlobId, commit::Commit, committedfile::CommittedFile, file::FileEntry, onetomany::branchparents::Parent, user::UserId}, get_workspace, new_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace_blobs_dir, workspace_db_path, workspace_workspace_db_path, write_file_entry, BLOBS_DIR};

pub async fn create_workspace(session_token: &String, repo_url: &Url, user_id: &UserId, name: &String, dir: &RelativePathBuf,) -> Result<(), PVCSError> {
    let workspace_dir = dir.join(name);
    let db_path = workspace_db_path(&workspace_dir);
    let db_path_buf = db_path.to_path("");
    let workspace_db_path =  workspace_workspace_db_path(&workspace_dir);
    let blobs_dir = workspace_blobs_dir(&workspace_dir);

    if db_path_buf.try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    if workspace_db_path.to_path("").try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    tokio::fs::create_dir_all(db_path_buf.parent().unwrap()).await?;
    println!("Downloading Db");
    let mut db_file = File::create(&db_path_buf).await?;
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
    tokio::fs::create_dir_all(&blobs_dir.to_path("")).await?;
    download_blobs(repo_url, session_token, &db_path, &blobs_dir).await?;
    println!("Download Blobs Complete");
    
    println!("Creating Workspace");
    new_workspace(&db_path, &workspace_db_path, user_id, repo_url)?;
    println!("Creating Workspace Complete");

    println!("Building Workspace");
    let working_parent = get_workspace(&open_workspace_db(&workspace_db_path)?)?.working_parent;
    build_workspace(workspace_dir, &db_path, blobs_dir, &working_parent).await?;
    println!("Building Workspace Complete");

    Ok(())
}

pub async fn download_blobs<'a>(server_url: &Url, bearer_token: &String, db_path: &RelativePathBuf, blobs_dir: &RelativePathBuf) -> Result<(), PVCSError> {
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

async fn donwload_blob(server_url: Url, bearer_token: String, blob_id: BlobId, blobs_dir: RelativePathBuf) -> Result<(), PVCSError> {
    let blob_path = blob_id.path();
    let blob_url = server_url.join(BLOBS_DIR().as_str())?.join(blob_path.as_str())?;
    let bytes = reqwest::Client::new()
        .get(blob_url)
        .bearer_auth(bearer_token)
        .send().await?
        .bytes().await?;

    let full_path = blobs_dir.join(blob_path);
    let full_path_buf = blobs_dir.to_path("");
    println!("Creating {:?} | Size: {}", &full_path, &bytes.len());
    tokio::fs::create_dir_all(full_path_buf.parent().unwrap()).await?;
    tokio::fs::write(full_path_buf, &bytes).await?;  
        
    Ok(())
}

pub async fn build_workspace(workspace_dir: RelativePathBuf, db_path: &RelativePathBuf, blobs_dir: RelativePathBuf, working_parent: &Option<Parent>) -> Result<(), PVCSError> {
    let Some(working_parent) = working_parent else {
        return Ok(())
    };
    
    let db = open_db(db_path)?;   
    let db_r = db.r_transaction()?;

    match working_parent {
        Parent::Branch(branch_id) => todo!(),
        Parent::Commit(commit_id) => {
            let commit = Commit::get(&db_r, commit_id)?.unwrap();
            let mut file_entries = HashMap::new();
            let _ = &commit.root_file_id.get_all_file_entries(&db_r, &mut file_entries, true)?;
            
            let mut join_set = JoinSet::new();

            for (relative_file_path, committed_file) in file_entries {
                join_set.spawn(write_file_entry(workspace_dir.clone(), relative_file_path.into(), blobs_dir.clone(), committed_file));
            }
            
            while let Some(_) = join_set.join_next().await { }
        },
    };

    Ok(())
}
