use std::{collections::HashSet, path::PathBuf};

use futures_util::StreamExt;
use tokio::{fs::File, io::AsyncWriteExt, task::JoinSet};

use crate::{auth::validation::serverurl::ServerUrl, blobs_dir, db::{blob::BlobId, commit::Commit, committedfile::CommittedFile, file::FileEntry, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent}, db_path, get_workspace, localconfig::localconfig::LocalConfig, new_workspace, open_db, open_workspace_db, pvcserror::PVCSError, workspace_absolute_path, workspace_db_path, write_file_entry};

pub async fn create_workspace(server_url: &ServerUrl, name: &String, dir: &PathBuf,) -> Result<(), PVCSError> {
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let Some(login_session) = local_config.sessions.get(&server_url) else {
        return Err(PVCSError::CommandError(format!("You are not signed in to {}", server_url.server_url)));
    };
    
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
        .get(server_url.extend(&["db"])?.extended_server_url)
        .bearer_auth(&login_session.access_token)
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
    download_blobs(server_url, &login_session.access_token, &workspace_dir).await?;
    tracing::debug!("Download Blobs Complete");

    tracing::debug!("Creating Workspace");
    new_workspace(&workspace_dir, &login_session.user.id, server_url).await?;
    tracing::debug!("Creating Workspace Complete");

    tracing::debug!("Building Workspace");
    let mut workspace_db = open_workspace_db(&workspace_dir).await?;
    let working_parent = get_workspace(&mut workspace_db).await?.working_parent.0;
    build_workspace(workspace_dir, &working_parent).await?;
    tracing::debug!("Building Workspace Complete");

    Ok(())
}

pub async fn download_blobs(server_url: &ServerUrl, bearer_token: &String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    let mut blob_ids = HashSet::<BlobId>::new();
    let mut join_set = JoinSet::new();
    let mut db = open_db(workspace_dir).await?;

    // FIXME: parallelize
    for committed_file in CommittedFile::all().exec(&mut db).await? {
        let FileEntry::File(file_blob_ids) = committed_file.entry.0 else {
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

async fn donwload_blob(server_url: ServerUrl, bearer_token: String, blob_id: BlobId, blobs_dir: PathBuf) -> Result<(), PVCSError> {
    let blob_url = server_url.extend(blob_id.url_segments())?.extended_server_url;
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
    let mut db = open_db(&workspace_dir).await?;

    match working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(&mut db).await? {
                build_workspace_files(&workspace_dir, &parent_commit, &mut db).await?;
            }
        },
        Parent::Commit(commit_id) => {
            let commit = Commit::filter_by_commit_id(commit_id).first().exec(&mut db).await?.unwrap();
            build_workspace_files(&workspace_dir, &commit, &mut db).await?;
        },
    };

    Ok(())
}

async fn build_workspace_files(workspace_dir: &PathBuf, commit: &Commit, db: &mut dyn toasty::Executor) -> Result<(), PVCSError> {
    let mut ancestries = vec![];
    Ancestry::get_decendents(db, &commit.root_file_id, &mut ancestries, true).await?;

    let mut join_set = JoinSet::new();
    for ancestry in ancestries {
        let committed_file = ancestry.committed_file().exec(db).await?;
        let path = ancestry.file_path().exec(db).await?;
        join_set.spawn(
            write_file_entry(
                workspace_absolute_path(&workspace_dir.clone(), &path.file_path),
                blobs_dir(&workspace_dir),
                committed_file.entry.0
            )
        );
    }
    join_set.join_all().await;

    Ok(())
}
