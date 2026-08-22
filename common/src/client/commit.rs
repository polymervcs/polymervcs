use std::{collections::{HashMap, HashSet}, path::PathBuf};

use fastcdc::v2020::StreamCDC;
use dioxus::prelude::*;
use reqwest::multipart::{Form, Part};
use serde::Serialize;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, filepath::FilePath, repository::{Repository, RepositoryId}}, full_path, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, pvcserror::PVCSError, workspace::{activemerge::ActiveMerge, manytomany::pendingfile::{PendingFile, PendingFileType}, op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}, workspace::{Workspace, WorkspaceId}}};

pub const COMMIT_ARGS_MESSAGE: &str = "message";
pub const COMMIT_ARGS_USER_ID: &str = "user_id";
pub const COMMIT_ARGS_CREATION_TIME: &str = "creation_time";
pub const COMMIT_ARGS_PARENT: &str = "parent";
pub const COMMIT_ARGS_MERGE: &str = "merge";
pub const COMMIT_ARGS_ROOT_FILE_ID: &str = "root_file_id";
pub const COMMIT_ARGS_NEW_BLOBS: &str = "new_blobs";
pub const COMMIT_ARGS_NEW_PATHS: &str = "new_paths";
pub const COMMIT_ARGS_NEW_ANCESTRIES: &str = "new_ancestries";
pub const COMMIT_ARGS_NEW_FILES: &str = "new_files";

pub async fn commit<'a>(message: String, workspace_dir: &PathBuf) -> Result<CommitId, PVCSError> {
    fn build_new_content(
        workspace_dir: &PathBuf,
        blob_size: &BlobSize,
        creation_time: &jiff::Timestamp,
        pending_file: &PendingFile,
        new_file_ids: &mut HashMap<String, FileId>,
        new_leaf_paths: &mut HashSet<String>,
        new_committed_files: &mut Vec<CommittedFile>,
        new_blobs: &mut HashSet<Blob>,
    ) -> Result<FileId, PVCSError> {
        add_parent_path_to_new_file_ids(creation_time, new_file_ids, &pending_file.file_path)?;

        let file_id = FileId::new(creation_time);
        new_file_ids.insert(pending_file.file_path.clone(), file_id);
        new_leaf_paths.insert(pending_file.file_path.clone());

        new_committed_files.push(CommittedFile {
            file_id,
            creation_time: *creation_time,
            entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file.file_path), blob_size, new_blobs)),
        });

        Ok(file_id)
    }

    async fn build_renamed_content(
        db: &mut dyn toasty::Executor,
        workspace_dir: &PathBuf,
        blob_size: &BlobSize,
        creation_time: &jiff::Timestamp,
        old_file_id: FileId,
        pending_file: &PendingFile,
        new_file_ids: &mut HashMap<String, FileId>,
        new_leaf_paths: &mut HashSet<String>,
        new_excluded_paths: &mut HashSet<String>,
        new_committed_files: &mut Vec<CommittedFile>,
        new_blobs: &mut HashSet<Blob>,
        subtree_pull_forwards: &mut Vec<(FileId, FileId)>,
    ) -> Result<(), PVCSError> {
        let old_path = FilePath::get_or_err(db, &old_file_id).await?.file_path;
        add_parent_path_to_new_file_ids(creation_time, new_file_ids, &old_path)?;
        new_excluded_paths.insert(old_path);

        let new_file_id = build_new_content(workspace_dir, blob_size, creation_time, pending_file, new_file_ids, new_leaf_paths, new_committed_files, new_blobs)?;

        if pending_file.is_dir {
            subtree_pull_forwards.push((old_file_id, new_file_id));
        }

        Ok(())
    }

    // Builds the Ancestry edge and FilePath row for every path in `new_file_ids`, keyed by the
    // path itself (each entry describes that path's own edge to its parent).
    fn build_new_ancestries_and_paths(new_file_ids: &HashMap<String, FileId>, creation_time: &jiff::Timestamp) -> (HashMap<String, Ancestry>, HashMap<String, FilePath>) {
        let mut new_ancestries = HashMap::new();
        let mut new_paths = HashMap::new();

        for (path, file_id) in new_file_ids {
            let parent_file_id = if path.is_empty() {
                FileId::default()
            } else {
                let parent_path = get_parent_path(path).unwrap_or_default();
                new_file_ids[&parent_path]
            };

            new_ancestries.insert(path.clone(), Ancestry {
                creation_time: *creation_time,
                parent_file_id,
                child_file_id: *file_id,
                committed_file: Default::default(),
                file_path: Default::default(),
            });
            new_paths.insert(path.clone(), FilePath {
                creation_time: *creation_time,
                file_id: *file_id,
                file_path: path.clone(),
            });
        }

        (new_ancestries, new_paths)
    }

    async fn init_prev_root(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<Option<Ancestry>, PVCSError> {
        let prev_root = match working_parent {
            Parent::Branch(branch_id) => {
                if let Some(parent_commit) = branch_id.get_parent_commit(db).await? {
                    //prev_parents.insert(String::new(), (parent_commit.root_file_id.clone(), new_root_file_id.clone()));
                    let Some(prev_root_from_branch) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &parent_commit.root_file_id).first().exec(db).await? else {
                        return Err(PVCSError::CommitError(format!("Ancestry {:?} does not exist", &parent_commit.root_file_id)));
                    };
                    Some(prev_root_from_branch)
                } else {
                    None
                }
            },
            Parent::Commit(commit_id) => {
                info!("adding previous children from last commit");
                let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
                    return Err(PVCSError::CommitError(format!("Commit {:?} does not exist", &commit_id)));
                };
                //prev_parents.insert(String::new(), (commit.root_file_id.clone(), new_root_file_id.clone()));
                let Some(prev_root_from_commit) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &commit.root_file_id).first().exec(db).await? else {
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

    fn add_parent_path_to_new_file_ids(creation_time: &jiff::Timestamp, new_file_ids: &mut HashMap<String, FileId>, child_path: &String) -> Result<(), PVCSError> {
        let Some(parent_path_str) = get_parent_path(child_path) else { return Ok(()); };

        if new_file_ids.contains_key(&parent_path_str) { return Ok(()); };
        new_file_ids.insert(parent_path_str.clone(), FileId::new(&creation_time));

        add_parent_path_to_new_file_ids(creation_time, new_file_ids, &parent_path_str)
    }

    // Re-attaches `prev_file_id`'s previous-commit children under `new_file_id`, reusing their
    // existing file_ids since they weren't themselves touched this commit. Paths already staged
    // this commit (`new_ancestries` already has an entry) or explicitly removed (`excluded_paths`)
    // are left alone.
    async fn add_old_children(
        db: &mut dyn toasty::Executor,
        new_ancestries: &mut HashMap<String, Ancestry>,
        creation_time: &jiff::Timestamp,
        prev_file_id: &FileId,
        new_file_id: &FileId,
        excluded_paths: &HashSet<String>,
    ) -> Result<(), PVCSError>{
        let children = Ancestry::filter_by_parent_file_id(prev_file_id).exec(db).await?;
        for ancestry in children {
            let path = ancestry.file_path().exec(db).await?;
            if excluded_paths.contains(&path.file_path) { continue; }
            new_ancestries.entry(path.file_path).or_insert(Ancestry {
                creation_time: *creation_time,
                parent_file_id: *new_file_id,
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

    async fn post_form(
        login_session: &LoginSession,
        server_url: &ServerUrl,
        message: &String,
        working_parent: &Parent,
        active_merge: &Option<ActiveMerge>,
        creation_time: &jiff::Timestamp,
        new_root_file_id: &FileId,
        new_ancestries: &HashMap<String, Ancestry>,
        new_paths: &HashMap<String, FilePath>,
        new_committed_files: &Vec<CommittedFile>,
        new_blobs: &HashSet<Blob>,
    ) -> Result<CommitId, PVCSError> {
        let mut form = Form::new();
        form = form.part(COMMIT_ARGS_MESSAGE, Part::text(message.clone()));
        form = form.part(COMMIT_ARGS_USER_ID, Part::text(serde_json::to_string(&login_session.user.id)?));
        form = form.part(COMMIT_ARGS_CREATION_TIME, Part::text(serde_json::to_string(&creation_time)?));
        form = form.part(COMMIT_ARGS_PARENT, Part::text(serde_json::to_string(&working_parent)?));
        form = form.part(COMMIT_ARGS_MERGE, Part::text(serde_json::to_string(&active_merge.as_ref().and_then(|active_merge| Some(active_merge.commit_id)))?));
        form = form.part(COMMIT_ARGS_ROOT_FILE_ID, Part::text(serde_json::to_string(&new_root_file_id)?));

        for new_blob in new_blobs {
            form = form.part(COMMIT_ARGS_NEW_BLOBS, Part::text(serde_json::to_string(&new_blob).unwrap()));
        };

        for new_ancestry in new_ancestries {
            form = form.part(COMMIT_ARGS_NEW_ANCESTRIES, Part::text(serde_json::to_string(&new_ancestry.1).unwrap()));
        };

        for new_path in new_paths {
            form = form.part(COMMIT_ARGS_NEW_PATHS, Part::text(serde_json::to_string(&new_path.1).unwrap()));
        };

        for new_committed_file in new_committed_files {
            form = form.part(COMMIT_ARGS_NEW_FILES, Part::text(serde_json::to_string(new_committed_file).unwrap()));
        };
        let form = form;

        let commit_url = server_url.extend(&["commit"])?;
        debug!("commit(): commit_url: {}", commit_url.extended_server_url);

        Ok(match reqwest::Client::new()
            .post(commit_url.extended_server_url)
            .bearer_auth(&login_session.access_token)
            .multipart(form)
            .send().await?
            .error_for_status().map_err(|err| PVCSError::ReqwestError(err))?
            .json::<CommitId>().await {
                Ok(commit_id) => commit_id,
                Err(err) => {
                    eprintln!("{:?}", err);
                    return Err(PVCSError::ReqwestError(err));
                },
            })
    }
    
    
    
    
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    
    let Some(login_session) = local_config.sessions.get(&workspace.server_url) else {
        return Err(PVCSError::CommandError(format!("You are not signed in to {}", &workspace.server_url.server_url)));
    };

    info!("opening workspace");
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let workspace_url = workspace.server_url.clone();

    let pending_files = get_workspace(&mut workspace_db).await?.pending_files().exec(&mut workspace_db).await?;
    let bearer_token = local_config.get_session_access_token(&workspace.server_url)?;
    info!("opening db");
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    let repository =  Repository::get_by_repository_id(&mut db, RepositoryId::default()).await?;

    info!("building commit");
    let creation_time = jiff::Timestamp::now();

    let new_root_file_id = FileId::new(&creation_time);
    let prev_root = init_prev_root(&mut db, &workspace.working_parent).await?;

    let mut new_file_ids = HashMap::new();
    new_file_ids.insert(String::new(), new_root_file_id);

    let mut new_leaf_paths = HashSet::new();
    let mut new_excluded_paths = HashSet::new();
    let mut new_committed_files = vec![];
    let mut new_blobs = HashSet::new();
    let mut subtree_pull_forwards = vec![];

    for pending_file in &pending_files {
        match pending_file.pending_file_type {
            PendingFileType::Add | PendingFileType::Changed { .. } => {
                build_new_content(workspace_dir, &repository.blob_size, &creation_time, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_committed_files, &mut new_blobs)?;
            },
            PendingFileType::Renamed { renamed_file_id } => {
                build_renamed_content(&mut db, workspace_dir, &repository.blob_size, &creation_time, renamed_file_id, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_excluded_paths, &mut new_committed_files, &mut new_blobs, &mut subtree_pull_forwards).await?;
            },
            PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                build_renamed_content(&mut db, workspace_dir, &repository.blob_size, &creation_time, renamed_and_changed_file_id, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_excluded_paths, &mut new_committed_files, &mut new_blobs, &mut subtree_pull_forwards).await?;
            },
            PendingFileType::Delete { .. } => {
                add_parent_path_to_new_file_ids(&creation_time, &mut new_file_ids, &pending_file.file_path)?;
                new_excluded_paths.insert(pending_file.file_path.clone());
            },
        }
    }

    let (mut new_ancestries, new_paths) = build_new_ancestries_and_paths(&new_file_ids, &creation_time);

    for (path, file_id) in &new_file_ids {
        if new_leaf_paths.contains(path) { continue; }
        new_committed_files.push(CommittedFile { file_id: *file_id, creation_time: creation_time.clone(), entry: toasty::Json(FileEntry::Directory) });
    }

    if let Some(prev_root) = &prev_root {
        let new_paths = new_file_ids.keys().cloned().collect::<HashSet<_>>();
        let hierarchy = Ancestry::get_hierarcy(&mut db, prev_root, &new_paths).await?;
        for (path, old_ancestry) in &hierarchy {
            let new_dir_id = new_file_ids[path];
            add_old_children(&mut db, &mut new_ancestries, &creation_time, &old_ancestry.child_file_id, &new_dir_id, &new_excluded_paths).await?;
        }
    }

    for (old_dir_id, new_dir_id) in &subtree_pull_forwards {
        add_old_children(&mut db, &mut new_ancestries, &creation_time, old_dir_id, new_dir_id, &new_excluded_paths).await?;
    }

    // Send new commit
    let commit_id = post_form(
        &login_session,
        &workspace.server_url,
        &message,
        &workspace.working_parent,
        &workspace.active_merge,
        &creation_time,
        &new_root_file_id,
        &new_ancestries,
        &new_paths,
        &new_committed_files, 
        &new_blobs,
    ).await?;

    // Clean up workspace
    debug!("cleaning up workspace");
    let mut tx = workspace_db.transaction().await?;
    for pending_file in pending_files {
        pending_file.delete().exec(&mut tx).await?;
    }
    Workspace::update_by_workspace_id(WorkspaceId::default())
        .active_merge(Option::None)
        .working_parent(Parent::Commit(commit_id))
        .exec(&mut tx)
        .await?;
    tx.commit().await?;

    download_db(&workspace_url, &bearer_token, workspace_dir).await?;

    Ok(commit_id)
}

pub async fn edit_commit_message(commit_id: CommitId, message: String, workspace_dir: &PathBuf) -> Result<(), PVCSError> {
    #[derive(Serialize)]
    struct EditCommitMessageArgs {
        commit_id: CommitId,
        message: String,
    }
    
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = local_config.get_session_access_token(&workspace.server_url)?;

    reqwest::Client::new()
        .patch(workspace.server_url.extend(&["api", "v1", "commit", "message"])?.extended_server_url)
        .bearer_auth(&bearer_token)
        .json(&EditCommitMessageArgs { commit_id, message })
        .send().await?
        .error_for_status()?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    Ok(())
}