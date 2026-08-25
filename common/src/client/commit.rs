use std::{collections::{HashMap, HashSet}, path::PathBuf};

use fastcdc::v2020::StreamCDC;
use dioxus::{fullstack::{encode_stream_frame, CborEncoding, Encoding}, prelude::*};
use serde::Serialize;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, blobs_dir, clientargs::{CommitFrame, CommitMeta}, db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::{Commit, CommitId}, committedfile::CommittedFile, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, filepath::FilePath, repository::{Repository, RepositoryId}}, full_path, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::{activemerge::ActiveMerge, manytomany::pendingfile::{PendingFile, PendingFileType}, op::{downloaddb::download_db, shouldupdatedb::open_and_update_db}, workspace::{Workspace, WorkspaceId}}};

pub async fn commit<'a>(message: String, workspace_dir: &PathBuf) -> Result<CommitId, anyhow::Error> {
    fn build_new_content(
        workspace_dir: &PathBuf,
        blob_size: &BlobSize,
        blobs_dir: &PathBuf,
        creation_time: &jiff::Timestamp,
        pending_file: &PendingFile,
        new_file_ids: &mut HashMap<String, FileId>,
        new_leaf_paths: &mut HashSet<String>,
        new_committed_files: &mut Vec<CommittedFile>,
        new_blob_ids: &mut HashSet<BlobId>,
        written_blob_ids: &mut HashSet<BlobId>,
    ) -> Result<FileId, anyhow::Error> {
        add_parent_path_to_new_file_ids(creation_time, new_file_ids, &pending_file.file_path)?;

        let file_id = FileId::new(creation_time);
        new_file_ids.insert(pending_file.file_path.clone(), file_id);
        new_leaf_paths.insert(pending_file.file_path.clone());

        new_committed_files.push(CommittedFile {
            file_id,
            creation_time: *creation_time,
            entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file.file_path), blob_size, blobs_dir, new_blob_ids, written_blob_ids)?),
        });

        Ok(file_id)
    }

    async fn build_renamed_content(
        db: &mut dyn toasty::Executor,
        workspace_dir: &PathBuf,
        blob_size: &BlobSize,
        blobs_dir: &PathBuf,
        creation_time: &jiff::Timestamp,
        old_file_id: FileId,
        pending_file: &PendingFile,
        new_file_ids: &mut HashMap<String, FileId>,
        new_leaf_paths: &mut HashSet<String>,
        new_excluded_paths: &mut HashSet<String>,
        new_committed_files: &mut Vec<CommittedFile>,
        new_blob_ids: &mut HashSet<BlobId>,
        written_blob_ids: &mut HashSet<BlobId>,
        subtree_pull_forwards: &mut Vec<(FileId, FileId)>,
    ) -> Result<(), anyhow::Error> {
        let old_path = FilePath::get_or_err(db, &old_file_id).await?.file_path;
        add_parent_path_to_new_file_ids(creation_time, new_file_ids, &old_path)?;
        new_excluded_paths.insert(old_path);

        let new_file_id = build_new_content(workspace_dir, blob_size, blobs_dir, creation_time, pending_file, new_file_ids, new_leaf_paths, new_committed_files, new_blob_ids, written_blob_ids)?;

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

    async fn init_prev_root(db: &mut dyn toasty::Executor, working_parent: &Parent) -> Result<Option<Ancestry>, anyhow::Error> {
        let prev_root = match working_parent {
            Parent::Branch(branch_id) => {
                if let Some(parent_commit) = branch_id.get_parent_commit(db).await? {
                    //prev_parents.insert(String::new(), (parent_commit.root_file_id.clone(), new_root_file_id.clone()));
                    let Some(prev_root_from_branch) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &parent_commit.root_file_id).first().exec(db).await? else {
                        return Err(anyhow::anyhow!("Ancestry {:?} does not exist", &parent_commit.root_file_id));
                    };
                    Some(prev_root_from_branch)
                } else {
                    None
                }
            },
            Parent::Commit(commit_id) => {
                info!("adding previous children from last commit");
                let Some(commit) = Commit::filter_by_commit_id(commit_id).first().exec(db).await? else {
                    return Err(anyhow::anyhow!("Commit {:?} does not exist", &commit_id));
                };
                //prev_parents.insert(String::new(), (commit.root_file_id.clone(), new_root_file_id.clone()));
                let Some(prev_root_from_commit) = Ancestry::filter_by_parent_file_id_and_child_file_id(&FileId::default(), &commit.root_file_id).first().exec(db).await? else {
                    return Err(anyhow::anyhow!("Ancestry {:?} does not exist", &commit.root_file_id));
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

    fn add_parent_path_to_new_file_ids(creation_time: &jiff::Timestamp, new_file_ids: &mut HashMap<String, FileId>, child_path: &String) -> Result<(), anyhow::Error> {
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
    ) -> Result<(), anyhow::Error>{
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

    fn create_file_entry(full_path: &PathBuf, blob_size: &BlobSize, blobs_dir: &PathBuf, new_blob_ids: &mut HashSet<BlobId>, written_blob_ids: &mut HashSet<BlobId>) -> Result<FileEntry, anyhow::Error> {
        if full_path.is_dir() {
            Ok(FileEntry::Directory)
        } else {
            Ok(FileEntry::File(to_blobs(&full_path, blob_size, blobs_dir, new_blob_ids, written_blob_ids)?))
        }
    }

    fn to_blobs(path: &PathBuf, blob_size: &BlobSize, blobs_dir: &PathBuf, new_blob_ids: &mut HashSet<BlobId>, written_blob_ids: &mut HashSet<BlobId>) -> Result<Vec<BlobId>, anyhow::Error> {
        let source = std::fs::File::open(path).unwrap();
        let mut file_hashes = vec![];
        for result in StreamCDC::new(source, blob_size.min, blob_size.average, blob_size.max) {
            let chunk = result.unwrap().data;
            let blob_id = BlobId::new(&chunk);
            file_hashes.push(blob_id);
            if new_blob_ids.insert(blob_id) {
                let blob = Blob { blob_id, bytes: chunk };
                if blob.write_if_new(blobs_dir)? {
                    written_blob_ids.insert(blob_id);
                }
            }
        }

        Ok(file_hashes)
    }

    async fn post_stream(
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
        new_blob_ids: &HashSet<BlobId>,
        blobs_dir: &PathBuf,
    ) -> Result<CommitId, anyhow::Error> {
        let mut frames = Vec::with_capacity(1 + new_ancestries.len() + new_paths.len() + new_committed_files.len());

        frames.push(CommitFrame::Meta(CommitMeta {
            message: message.clone(),
            creation_time: *creation_time,
            parent: working_parent.clone(),
            merge: active_merge.as_ref().map(|active_merge| active_merge.commit_id),
            root_file_id: *new_root_file_id,
        }));
        frames.extend(new_ancestries.values().cloned().map(CommitFrame::Ancestry));
        frames.extend(new_paths.values().cloned().map(CommitFrame::Path));
        frames.extend(new_committed_files.iter().cloned().map(CommitFrame::File));

        // The server takes this as a `ChunkedByteStream` (`Streaming<Bytes, CborEncoding>`), which
        // decodes each length-prefixed frame's payload as a `Bytes` value - so each frame here
        // wraps a `CommitFrame`'s own raw CBOR encoding inside that outer framing.
        fn encode_commit_frame(frame: CommitFrame) -> Result<bytes::Bytes, std::io::Error> {
            let raw = CborEncoding::to_bytes(frame)
                .ok_or_else(|| std::io::Error::other("Failed to encode commit frame"))?;
            encode_stream_frame::<bytes::Bytes, CborEncoding>(raw)
                .ok_or_else(|| std::io::Error::other("Failed to encode commit frame"))
        }

        // Blobs are read back from the workspace's local blob cache (see to_blobs, which wrote
        // them there while the commit was being built) one at a time as the request body is
        // polled, instead of being kept in memory for the whole commit alongside `frames`.
        let blobs_dir = blobs_dir.clone();
        let blob_ids: Vec<BlobId> = new_blob_ids.iter().copied().collect();
        let blob_frames = blob_ids.into_iter().map(move |blob_id| {
            let blob = Blob::read(&blob_id, &blobs_dir)
                .ok_or_else(|| std::io::Error::other(format!("Blob {blob_id:?} missing from local blob cache")))?;
            encode_commit_frame(CommitFrame::Blob(blob))
        });

        let metadata_frames = frames.into_iter().map(encode_commit_frame);

        let body = futures_util::stream::iter(blob_frames.chain(metadata_frames));

        let commit_url = server_url.extend(&["api", "v1", "commit"])?;
        debug!("commit(): commit_url: {}", commit_url.extended_server_url);

        Ok(match reqwest::Client::new()
            .post(commit_url.extended_server_url)
            .bearer_auth(&login_session.access_token)
            .header(reqwest::header::CONTENT_TYPE, CborEncoding::stream_content_type())
            .body(reqwest::Body::wrap_stream(body))
            .send().await?
            .error_for_status()?
            .json::<CommitId>().await {
                Ok(commit_id) => commit_id,
                Err(err) => {
                    error!("{:?}", err);
                    return Err(err.into());
                },
            })
    }
    
    
    
    
    let local_config = LocalConfig::read(&LocalConfig::path())?;
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    
    let Some(login_session) = local_config.sessions.get(&workspace.server_url) else {
        return Err(anyhow::anyhow!("You are not signed in to {}", &workspace.server_url.server_url));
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
    let mut new_blob_ids = HashSet::new();
    let mut written_blob_ids = HashSet::new();
    let mut subtree_pull_forwards = vec![];
    let blobs_dir = blobs_dir(workspace_dir);

    let commit_id = match async {
        for pending_file in &pending_files {
            match pending_file.pending_file_type {
                PendingFileType::Add | PendingFileType::Changed { .. } => {
                    build_new_content(workspace_dir, &repository.blob_size, &blobs_dir, &creation_time, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_committed_files, &mut new_blob_ids, &mut written_blob_ids)?;
                },
                PendingFileType::Renamed { renamed_file_id } => {
                    build_renamed_content(&mut db, workspace_dir, &repository.blob_size, &blobs_dir, &creation_time, renamed_file_id, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_excluded_paths, &mut new_committed_files, &mut new_blob_ids, &mut written_blob_ids, &mut subtree_pull_forwards).await?;
                },
                PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                    build_renamed_content(&mut db, workspace_dir, &repository.blob_size, &blobs_dir, &creation_time, renamed_and_changed_file_id, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_excluded_paths, &mut new_committed_files, &mut new_blob_ids, &mut written_blob_ids, &mut subtree_pull_forwards).await?;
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
        post_stream(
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
            &new_blob_ids,
            &blobs_dir,
        ).await
    }.await {
        Ok(commit_id) => commit_id,
        Err(err) => {
            for blob_id in &written_blob_ids {
                if let Err(delete_err) = blob_id.delete(&blobs_dir) {
                    error!("Failed to roll back local blob {blob_id:?} after a failed commit: {delete_err}");
                }
            }
            return Err(err);
        },
    };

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

pub async fn edit_commit_message(commit_id: CommitId, message: String, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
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