use std::{collections::{HashMap, HashSet}, path::PathBuf};

use fastcdc::v2020::StreamCDC;
use reqwest::multipart::{Form, Part};

use crate::{client::createworkspace::extend_repo_url, db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::{Commit, CommitId}, committedfile::CommittedFile, datetime::DateTime, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, op::commit::{COMMIT_ARGS_CREATION_TIME, COMMIT_ARGS_MERGE, COMMIT_ARGS_MESSAGE, COMMIT_ARGS_NEW_ANCESTRIES, COMMIT_ARGS_NEW_BLOBS, COMMIT_ARGS_NEW_FILES, COMMIT_ARGS_NEW_PATHS, COMMIT_ARGS_PARENT, COMMIT_ARGS_ROOT_FILE_ID, COMMIT_ARGS_USER_ID}, path::FilePath, repository::{Repository, RepositoryId}}, full_path, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{activemerge::ActiveMerge, manytomany::pendingfile::{PendingFile, PendingFileType}, op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}, workspace::{Workspace, WorkspaceId}}};

pub async fn commit<'a>(local_config: &LocalConfig, message: String, workspace_dir: &PathBuf) -> Result<CommitId, PVCSError> {
    let config = LocalConfig::read(&LocalConfig::path())?;
    let Some(user_id) = config.get_active_user_id() else {
        return Err(PVCSError::CommitError("You do not appear to be logged in".to_owned()));
    };

    tracing::info!("opening workspace");
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let workspace_url = workspace.repository_url.clone();
    let pending_files = PendingFile::get_all(&mut workspace_db).await?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    tracing::info!("opening db");
    let mut db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;

    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(&mut db).await? else {
        return Err(PVCSError::CommitError("repository does not exist".to_owned()));
    };

    let creation_time = DateTime(jiff::Timestamp::now());


    let new_root_file_id = FileId::new(&creation_time); //create_new_root(&creation_time, &mut new_ancestries, &mut new_committed_files, &mut new_paths);
    let prev_root = init_prev_root(&mut db, &workspace.working_parent).await?;

    let mut new_file_ids = HashMap::new();
    let mut new_ancestries = HashMap::new();
    let mut new_paths = HashMap::new();

    // Add all pending files to new_file_ids
    for pending_file in &pending_files {
        new_file_ids.insert(pending_file.file_path.clone(), FileId::new(&creation_time));
    }

    for pending_file in &pending_files {
        // Recursively walk up hierarchy and create new file_ids for each pending file and path ancestor
        add_parent_path_to_new_file_ids(&creation_time, &mut new_file_ids, &pending_file.file_path)?;
    }

    // Create new ancestries and paths for all new parents
    for (path, file_id) in &new_file_ids {
        add_new_ancestries(&mut new_ancestries, &mut new_paths, &new_file_ids, path, file_id)?;
    }

    if let Some(prev_root) = prev_root {
        // re-add all previous children
        let paths = (&new_ancestries).keys().map(|a| a.clone()).collect::<HashSet<_>>();
        let _hierarchy = Ancestry::get_hierarcy(&mut db, &prev_root, &paths).await?;
    }

    let mut new_committed_files = vec![];
    let mut new_blobs = HashSet::new();

    // Build up new ancestries
    for pending_file in &pending_files {
        // Assume we're adding new ancestries sorted by path in alphabetical order
        // Therefore new dirs will be added before any of their children

        // let parent_path = String::from(PathBuf::from(&pending_file.file_path).parent().unwrap().to_string_lossy());
        // let parent_ancestry =  new_ancestries.get_mut(&parent_path).expect("Parent Ancestry does not exist yet");
        // let parent_file_id = parent_ancestry.child_file_id.clone();

        match pending_file.pending_file_type {
            PendingFileType::Add => {
                let parent_path = String::from(PathBuf::from(&pending_file.file_path).parent().unwrap().to_string_lossy());
                let parent_file_id = new_ancestries.get(&parent_path).expect("Parent Ancestry does not exist yet").child_file_id.clone();

                let file_id = FileId::new(&creation_time);

                new_ancestries.insert(pending_file.file_path.clone(), Ancestry {
                    parent_file_id,
                    child_file_id: file_id,
                    committed_file: Default::default(),
                    file_path: Default::default(),
                });
                new_paths.insert(pending_file.file_path.clone(), FilePath {
                    file_id,
                    file_path: pending_file.file_path.clone(),
                });
                new_committed_files.push(CommittedFile {
                    file_id,
                    entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file.file_path), &repository.blob_size, &mut new_blobs)),
                });
            },
            PendingFileType::Changed { .. } => {
                let parent_path = String::from(PathBuf::from(&pending_file.file_path).parent().unwrap().to_string_lossy());
                let parent_file_id = new_ancestries.get(&parent_path).expect("Parent Ancestry does not exist yet").child_file_id.clone();

                let file_id = FileId::new(&creation_time);

                new_ancestries.insert(pending_file.file_path.clone(), Ancestry {
                    parent_file_id,
                    child_file_id: file_id,
                    committed_file: Default::default(),
                    file_path: Default::default(),
                });
                new_paths.insert(pending_file.file_path.clone(), FilePath {
                    file_id,
                    file_path: pending_file.file_path.clone(),
                });
                new_committed_files.push(CommittedFile {
                    file_id,
                    entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file.file_path), &repository.blob_size, &mut new_blobs)),
                });
            },
            PendingFileType::Renamed { .. } => {

            },
            PendingFileType::RenamedAndChanged { .. } => {

            },
            PendingFileType::Delete { .. } => {
                new_ancestries.remove(&pending_file.file_path);
                new_paths.remove(&pending_file.file_path);
            },
        }
    }

    // Create new commited files & paths, and remove deleted ancestries
    for pending_file in &pending_files {
        let file_id = new_ancestries.get(&pending_file.file_path).unwrap().child_file_id;
        let pending_file_path = pending_file.file_path.clone();

        match pending_file.pending_file_type {
            PendingFileType::Add => {
                new_committed_files.push(CommittedFile {
                    file_id,
                    entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs)),
                });
                new_paths.insert(pending_file_path.clone(), FilePath {
                    file_id,
                    file_path: pending_file_path,
                });
            },
            PendingFileType::Changed { .. } => {
                new_committed_files.push(CommittedFile {
                    file_id,
                    entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs)),
                });
                new_paths.insert(pending_file_path.clone(), FilePath {
                    file_id,
                    file_path: pending_file_path,
                });
            },
            PendingFileType::Delete { .. } => {
                new_ancestries.remove(&pending_file_path);
                new_paths.remove(&pending_file_path);
            }
            PendingFileType::Renamed { .. } => {
                new_committed_files.push(CommittedFile {
                    file_id,
                    entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs)),
                });
                new_paths.insert(pending_file_path.clone(), FilePath {
                    file_id,
                    file_path: pending_file_path,
                });
            },
            PendingFileType::RenamedAndChanged { .. } => {
                new_committed_files.push(CommittedFile {
                    file_id,
                    entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file_path), &repository.blob_size, &mut new_blobs)),
                });
                new_paths.insert(pending_file_path.clone(), FilePath {
                    file_id,
                    file_path: pending_file_path,
                });
            },
        }
    }

    // Create new commited files
    // TODO

    let commit_id = {
        let mut form = Form::new();
        form = form.part(COMMIT_ARGS_MESSAGE, Part::text(message));
        form = form.part(COMMIT_ARGS_USER_ID, Part::text(serde_json::to_string(&user_id).unwrap()));
        form = form.part(COMMIT_ARGS_CREATION_TIME, Part::text(serde_json::to_string(&creation_time).unwrap()));
        form = form.part(COMMIT_ARGS_PARENT, Part::text(serde_json::to_string(&workspace.working_parent).unwrap()));
        form = form.part(COMMIT_ARGS_MERGE, Part::text(serde_json::to_string(&workspace.active_merge.as_ref().map(|active_merge| active_merge.commit_id.clone())).unwrap()));
        form = form.part(COMMIT_ARGS_ROOT_FILE_ID, Part::text(serde_json::to_string(&new_root_file_id).unwrap()));

        for new_blob in &new_blobs {
            form = form.part(COMMIT_ARGS_NEW_BLOBS, Part::text(serde_json::to_string(&new_blob).unwrap()));
        };

        for new_ancestry in &new_ancestries {
            form = form.part(COMMIT_ARGS_NEW_ANCESTRIES, Part::text(serde_json::to_string(&new_ancestry.1).unwrap()));
        };

        for new_path in &new_paths {
            form = form.part(COMMIT_ARGS_NEW_PATHS, Part::text(serde_json::to_string(&new_path.1).unwrap()));
        };

        for new_committed_file in &new_committed_files {
            form = form.part(COMMIT_ARGS_NEW_FILES, Part::text(serde_json::to_string(new_committed_file).unwrap()));
        };
        let form = form;

        let commit_url = extend_repo_url(&workspace.repository_url, &["commit"]);
        tracing::debug!("commit(): commit_url: {commit_url}");

        let token = local_config.get_active_session_access_token()?;
        let commit_id = match reqwest::Client::new()
            .post(commit_url)
            .bearer_auth(&token)
            .multipart(form)
            .send().await?
            .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
            .json::<CommitId>().await {
                Ok(commit_id) => commit_id,
                Err(err) => {
                    eprintln!("{:?}", err);
                    return Err(PVCSError::ReqwestError(err));
                },
            };

        // Clean up workspace
        tracing::debug!("cleaning up workspace");
        let mut tx = workspace_db.transaction().await?;
        for pending_file in pending_files {
            pending_file.delete().exec(&mut tx).await?;
        }
        Workspace::update_by_workspace_id(WorkspaceId::default())
            .active_merge(Option::<toasty::Json<ActiveMerge>>::None)
            .working_parent(Parent::Commit(commit_id))
            .exec(&mut tx)
            .await?;
        tx.commit().await?;

        download_db(&workspace_url, &token, workspace_dir).await?;

        commit_id
    };

    Ok(commit_id)
}

fn create_new_root(
    creation_time: &DateTime,
    new_ancestries: &mut HashMap<String, Ancestry>,
    new_committed_files: &mut Vec<CommittedFile>,
    new_paths: &mut HashMap<String, FilePath>,
) -> FileId {
    let file_id = FileId::new(creation_time);
    let path = String::new();

    new_ancestries.insert(path.clone(), Ancestry {
        parent_file_id: FileId::default(),
        child_file_id: file_id,
        committed_file: Default::default(),
        file_path: Default::default(),
    });
    new_committed_files.push(CommittedFile { file_id, entry: toasty::Json(FileEntry::Directory), });
    new_paths.insert(path.clone(), FilePath { file_id, file_path: path, });

    file_id
}

async fn init_prev_root(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<Option<Ancestry>, PVCSError> {
    let prev_root = match working_parent {
        Parent::Branch(branch_id) => {
            if let Some(parent_commit) = branch_id.get_parent_commit(db).await? {
                //prev_parents.insert(String::new(), (parent_commit.root_file_id.clone(), new_root_file_id.clone()));
                let Some(prev_root_from_branch) = Ancestry::get(db, &FileId::default(), &parent_commit.root_file_id).await? else {
                    return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &parent_commit.root_file_id)));
                };
                Some(prev_root_from_branch)
            } else {
                None
            }
        },
        Parent::Commit(commit_id) => {
            tracing::info!("adding previous children from last commit");
            let Some(commit) = Commit::get(db, commit_id).await? else {
                return Err(PVCSError::CommitError(format!("Commit {:?} does not exist", &commit_id)));
            };
            //prev_parents.insert(String::new(), (commit.root_file_id.clone(), new_root_file_id.clone()));
            let Some(prev_root_from_commit) = Ancestry::get(db, &FileId::default(), &commit.root_file_id).await? else {
                return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &commit.root_file_id)));
            };
            Some(prev_root_from_commit)
        },
    };

    Ok(prev_root)
}

fn get_parent_path(child_path: &String) -> Option<String>{
    let child_pathbuf = PathBuf::from(child_path);
    let Some(parent_path) = child_pathbuf.parent() else { return None; };
    Some(String::from(parent_path.to_string_lossy()))
}

fn add_parent_path_to_new_file_ids(creation_time: &DateTime, new_file_ids: &mut HashMap<String, FileId>, child_path: &String) -> Result<(), PVCSError> {
    let Some(parent_path_str) = get_parent_path(child_path) else { return Ok(()); };

    if new_file_ids.contains_key(&parent_path_str) { return Ok(()); };
    new_file_ids.insert(parent_path_str.clone(), FileId::new(&creation_time));

    add_parent_path_to_new_file_ids(creation_time, new_file_ids, &parent_path_str)
}

fn add_new_ancestries(
    new_ancestries: &mut HashMap<String, Ancestry>,
    new_paths: &mut HashMap<String, FilePath>,
    new_file_ids: &HashMap<String, FileId>,
    path: &String,
    file_id: &FileId
) -> Result<(), PVCSError> {
    let Some(parent_path) = get_parent_path(path) else { return Ok(()); };
    let parent_file_id = new_file_ids.get(&parent_path).copied().unwrap_or_default();

    new_ancestries.insert(parent_path.clone(), Ancestry {
        parent_file_id,
        child_file_id: file_id.clone(),
        committed_file: Default::default(),
        file_path: Default::default(),
    });
    new_paths.insert(parent_path, FilePath {
        file_id: file_id.clone(),
        file_path: path.clone(),
    });
    Ok(())
}

async fn add_old_children(
    db: &mut dyn toasty::Executor,
    new_ancestries: &mut HashMap<String, Ancestry>,
    prev_file_id: &FileId,
    new_file_id: &FileId,
) -> Result<(), PVCSError>{
    let children = Ancestry::get_children(db, prev_file_id).await?;
    for ancestry in children {
        let path = ancestry.file_path().exec(db).await?;
        new_ancestries.insert(path.file_path, Ancestry {
            parent_file_id: new_file_id.clone(),
            child_file_id: ancestry.child_file_id,
            committed_file: Default::default(),
            file_path: Default::default(),
        });
    }
    Ok(())
}

fn create_file_entry(full_path: &PathBuf, blob_size: &BlobSize, new_blobs: &mut HashSet<Blob>) -> FileEntry {
    if full_path.is_dir() {
        FileEntry::Directory
    } else {
        let mut file_hashes = Vec::new();
        for blob in to_blobs(&full_path, blob_size) {
            file_hashes.push(blob.blob_id);
            new_blobs.insert(blob);
        }
        FileEntry::File(file_hashes)
    }
}

fn to_blobs(path: &PathBuf, blob_size: &BlobSize) -> Vec<Blob> {
    let source = std::fs::File::open(path).unwrap();
    let mut blobs = vec![];
    for result in StreamCDC::new(source, blob_size.min, blob_size.average, blob_size.max) {
        let chunk = &result.unwrap().data[..];
        blobs.push(Blob {
            blob_id: BlobId::new(chunk),
            bytes: chunk.into(),
        });
    }

    blobs
}
