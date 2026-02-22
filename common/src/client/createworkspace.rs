use std::{collections::HashSet, path::PathBuf};

use futures_util::StreamExt;
use native_db::transaction::RTransaction;
use tokio::{fs::File, io::AsyncWriteExt, task::JoinSet};
use url::Url;

use crate::{blobs_dir, db::{blob::BlobId, commit::Commit, committedfile::CommittedFile, file::FileEntry, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, path::Path, user::UserId}, db_path, get_workspace_from_rw, new_workspace, open_db, open_workspace_db, pvcserror::PVCSError, root_dir, workspace_absolute_path, workspace_db_path, write_file_entry};

pub fn extend_repo_url<I>(repo_url: &Url, segments: I) -> Url where I: IntoIterator, I::Item: AsRef<str>, {
    let mut extended_url  = repo_url.clone();
    extended_url.path_segments_mut().unwrap().pop_if_empty().extend(segments);
    extended_url
}

pub async fn create_workspace(session_token: &String, repo_url: &Url, user_id: &UserId, name: &String, dir: &PathBuf,) -> Result<(), PVCSError> {
    let workspace_dir = dir.join(name);
    if db_path(&workspace_dir).try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }
    if workspace_db_path(&workspace_dir).try_exists()? {
        return Err(PVCSError::CommitError(format!("A version control repo already seems to exist at {}", name)));
    }

    let db_path = db_path(&workspace_dir);
    tokio::fs::create_dir_all(db_path.parent().unwrap()).await?;
    let mut db_file = File::create(&db_path).await?;
    drop(db_path);

    #[cfg(not(unix))]
    {
        tracing::debug!("Hiding Workspace");
        hf::hide(root_dir(&workspace_dir))?;
    }

    tracing::debug!("Downloading Db");
    let mut db_stream = reqwest::Client::new()
        .get(extend_repo_url(repo_url, &["db"]))
        .bearer_auth(session_token)
        .send().await?
        .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
        .bytes_stream();

    while let Some(chunk_result) = db_stream.next().await {
        let chunk = chunk_result?;
        db_file.write_all(&chunk).await?;
    }
    db_file.flush().await?;
    tracing::debug!("Download Db Complete");

    tracing::debug!("Downloading Blobs");
    tokio::fs::create_dir_all(&blobs_dir(&workspace_dir)).await?;
    download_blobs(repo_url, session_token, &workspace_dir).await?;
    tracing::debug!("Download Blobs Complete");

    tracing::debug!("Creating Workspace");
    new_workspace(&workspace_dir, user_id, repo_url).await?;
    tracing::debug!("Creating Workspace Complete");

    tracing::debug!("Building Workspace");
    let workspace_db = open_workspace_db(&workspace_dir)?;
    let workspace_db_rw = workspace_db.rw_transaction()?;
    let working_parent = get_workspace_from_rw(&workspace_db_rw)?.working_parent;
    build_workspace(workspace_dir, &working_parent).await?;
    tracing::debug!("Building Workspace Complete");

    Ok(())
}

pub async fn download_blobs<'a>(server_url: &Url, bearer_token: &String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    let mut blob_ids = HashSet::<BlobId>::new();
    let mut join_set = JoinSet::new();
    let db = open_db(workspace_dir)?;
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
        join_set.spawn(donwload_blob(server_url.clone(), bearer_token.clone(), blob_id, blobs_dir(workspace_dir)));
    }

    while let Some(_) = join_set.join_next().await { }

    Ok(())
}

async fn donwload_blob(server_url: Url, bearer_token: String, blob_id: BlobId, blobs_dir: PathBuf) -> Result<(), PVCSError> {
    let blob_url = extend_repo_url(&server_url, blob_id.url_segments());
    let response = match reqwest::Client::new()
        .get(blob_url)
        .bearer_auth(bearer_token)
        .send().await?
        .error_for_status() {
        Ok(res) => res,
        Err(err) => {
            tracing::error!("{:?}", err);
            return Err(PVCSError::ReqwestError(err));
        }
    };

    let bytes = match response.bytes().await {
        Ok(bytes) => bytes,
        Err(err) => {
            tracing::error!("{:?}", err);
            return Err(PVCSError::ReqwestError(err));
        }
    };

    let full_path = blobs_dir.join(blob_id.path());
    tracing::debug!("Creating {:?} | Size: {}", &full_path, &bytes.len());
    tokio::fs::create_dir_all(full_path.parent().unwrap()).await?;
    tokio::fs::write(full_path, &bytes).await?;

    Ok(())
}

pub async fn build_workspace(workspace_dir: PathBuf, working_parent: &Parent) -> Result<(), PVCSError> {
    let db = open_db(&workspace_dir)?;
    let db_r = db.r_transaction()?;

    match working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(&db_r)? {
                build_workspace_files(&workspace_dir, &parent_commit, &db_r).await?;
            }
        },
        Parent::Commit(commit_id) => {
            let commit = Commit::get(&db_r, commit_id)?.unwrap();
            build_workspace_files(&workspace_dir, &commit, &db_r).await?;
        },
    };

    Ok(())
}

async fn build_workspace_files<'a>(workspace_dir: &PathBuf, commit: &Commit, db_r: &RTransaction<'a>) -> Result<(), PVCSError> {
    let mut ancestries = vec![];
    let Some(root_ancestry) = Ancestry::get_child(&db_r, &commit.root_file_id)? else {
        return Err(PVCSError::CreateWorkspace(format!("Ancestry with file id {:?} not found", &commit.root_file_id)));
    };
    Ancestry::get_decendents(&db_r, &root_ancestry, &mut ancestries, true)?;
    
    
    let mut join_set = JoinSet::new();
    for ancestry in ancestries {
        let Some(committed_file) = CommittedFile::get(&db_r, &ancestry.child_file_id)? else {
            return Err(PVCSError::CreateWorkspace(format!("CommittedFile with id {:?} not found", &ancestry.child_file_id)));
        };
        let Some(path) = Path::get(db_r, &committed_file.file_id)? else {
            return Err(PVCSError::CreateWorkspace(format!("Path with {:?} not found", &committed_file.file_id)));
        };
        join_set.spawn(
            write_file_entry(
                workspace_absolute_path(&workspace_dir.clone(), &path.path),
                blobs_dir(&workspace_dir),
                committed_file.entry
            )
        );
    }
    join_set.join_all().await;

    Ok(())
}
