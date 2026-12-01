use std::{collections::{HashMap, HashSet}, future::Future, path::PathBuf, pin::Pin};

use anyhow::Context;
use fastcdc::v2020::StreamCDC;
use dioxus::{fullstack::{encode_stream_frame, CborEncoding, Encoding}, prelude::*};
use serde::Serialize;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, blobs_dir, client::{ServerErrorMessage, heartbeat::heartbeat, refresh::ensure_fresh_session, switch::move_working_parent, transport::{SendToServer, client}}, clientargs::{CommitFrame, CommitMeta}, db::{blob::{Blob, BlobId}, blobsize::BlobSize, commit::CommitId, committedfile::CommittedFile, diff::Rename, file::{FileEntry, FileId}, manytomany::ancestry::Ancestry, onetomany::branchparents::Parent, filepath::FilePath, repository::{Repository, RepositoryId}}, full_path, get_workspace, localconfig::localconfig::LocalConfig, open_workspace_db, workspace::{activemerge::ActiveMerge, manytomany::pendingfile::{PendingFile, PendingFileType}, op::{downloaddb::download_db, refreshignored::refresh_ignored_folders, shouldupdatedb::open_and_update_db}, workspace::{Workspace, WorkspaceId}}};

pub async fn commit<'a>(message: &String, workspace_dir: &PathBuf) -> Result<CommitId, anyhow::Error> {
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
        add_parent_path_to_new_file_ids(creation_time, new_file_ids, &pending_file.path)?;

        let file_id = FileId::new(creation_time);
        new_file_ids.insert(pending_file.path.clone(), file_id);
        new_leaf_paths.insert(pending_file.path.clone());

        new_committed_files.push(CommittedFile {
            file_id,
            creation_time: *creation_time,
            entry: toasty::Json(create_file_entry(&full_path(workspace_dir, &pending_file.path), blob_size, blobs_dir, new_blob_ids, written_blob_ids)?),
            ..Default::default()
        });

        Ok(file_id)
    }

    async fn build_renamed_content(
        db: &mut dyn toasty::Executor,
        workspace_db: &mut dyn toasty::Executor,
        prev_root: &Option<Ancestry>,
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
        subtree_pull_forwards: &mut Vec<(FileId, String, String)>,
    ) -> Result<(), anyhow::Error> {
        let old_path = PendingFile::renamed_from(db, &pending_file.path, &old_file_id).await?;
        add_parent_path_to_new_file_ids(creation_time, new_file_ids, &old_path)?;
        new_excluded_paths.insert(old_path.clone());

        build_new_content(workspace_dir, blob_size, blobs_dir, creation_time, pending_file, new_file_ids, new_leaf_paths, new_committed_files, new_blob_ids, written_blob_ids)?;

        if pending_file.is_dir {
            // An earlier commit of only some pending files may have committed something under the old path
            // since the rename, giving the folder there a new file_id, so pull forward what's there now.
            let old_file_id = match prev_root {
                Some(prev_root) => {
                    let committed_path = PendingFile::committed_path(workspace_db, db, &old_path).await?;
                    Ancestry::get_at_path(db, prev_root, &committed_path).await?.map_or(old_file_id, |ancestry| ancestry.child_file_id)
                },
                None => old_file_id,
            };
            subtree_pull_forwards.push((old_file_id, old_path, pending_file.path.clone()));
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
                ..Default::default()
            });
            new_paths.insert(path.clone(), FilePath {
                creation_time: *creation_time,
                file_id: *file_id,
                path: path.clone(),
                ..Default::default()
            });
        }

        (new_ancestries, new_paths)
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
            if excluded_paths.contains(&path.path) { continue; }
            new_ancestries.entry(path.path).or_insert(Ancestry {
                creation_time: *creation_time,
                parent_file_id: *new_file_id,
                child_file_id: ancestry.child_file_id,
                ..Default::default()
            });
        }
        Ok(())
    }

    // Copies a renamed folder's previous-commit contents to its new path. Each copy gets a new
    // file_id, since a FilePath belongs to a file_id and the old ones still name the old path.
    // Paths staged this commit take precedence, and removed ones (`excluded_paths`) are skipped.
    fn pull_forward_renamed<'a>(
        db: &'a mut dyn toasty::Executor,
        creation_time: &'a jiff::Timestamp,
        old_dir_id: FileId,
        old_dir_path: PathBuf,
        new_dir_path: PathBuf,
        excluded_paths: &'a HashSet<String>,
        new_leaf_paths: &'a HashSet<String>,
        new_file_ids: &'a mut HashMap<String, FileId>,
        new_ancestries: &'a mut HashMap<String, Ancestry>,
        new_paths: &'a mut HashMap<String, FilePath>,
        new_committed_files: &'a mut Vec<CommittedFile>,
    ) -> Pin<Box<dyn Future<Output = Result<(), anyhow::Error>> + Send + 'a>> {
        Box::pin(async move {
            let new_dir_id = new_file_ids[new_dir_path.to_string_lossy().as_ref()];

            for ancestry in Ancestry::filter_by_parent_file_id(&old_dir_id).exec(db).await? {
                // Only the name comes from the old FilePath, in case it names an out-of-date folder
                let Some(name) = PathBuf::from(ancestry.file_path().exec(db).await?.path).file_name().map(|name| name.to_owned()) else { continue; };
                let old_path = old_dir_path.join(&name);
                let new_path = new_dir_path.join(&name);
                let new_path_str = String::from(new_path.to_string_lossy());

                if excluded_paths.contains(old_path.to_string_lossy().as_ref()) || excluded_paths.contains(&new_path_str) { continue; }
                if new_leaf_paths.contains(&new_path_str) { continue; }

                let committed_file = ancestry.committed_file().exec(db).await?;
                let is_dir = committed_file.entry.0.is_dir();

                // A folder already staged here (as the parent of something new under it) keeps its file_id
                // and just gets the rest of its old contents.
                if !new_file_ids.contains_key(&new_path_str) {
                    let file_id = FileId::new(creation_time);
                    new_file_ids.insert(new_path_str.clone(), file_id);
                    new_ancestries.insert(new_path_str.clone(), Ancestry {
                        creation_time: *creation_time,
                        parent_file_id: new_dir_id,
                        child_file_id: file_id,
                        ..Default::default()
                    });
                    new_paths.insert(new_path_str.clone(), FilePath {
                        creation_time: *creation_time,
                        file_id,
                        path: new_path_str.clone(),
                        ..Default::default()
                    });
                    new_committed_files.push(CommittedFile { file_id, creation_time: *creation_time, entry: committed_file.entry, ..Default::default() });
                }

                if is_dir {
                    pull_forward_renamed(db, creation_time, ancestry.child_file_id, old_path, new_path, excluded_paths, new_leaf_paths, new_file_ids, new_ancestries, new_paths, new_committed_files).await?;
                }
            }

            Ok(())
        })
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
        for result in StreamCDC::new(source, blob_size.min.try_into().unwrap(), blob_size.average.try_into().unwrap(), blob_size.max.try_into().unwrap()) {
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
        workspace_name: &String,
        working_parent: &Parent,
        active_merge: &Option<ActiveMerge>,
        new_root_file_id: &FileId,
        renames: &Vec<Rename>,
        new_ancestries: &HashMap<String, Ancestry>,
        new_paths: &HashMap<String, FilePath>,
        new_committed_files: &Vec<CommittedFile>,
        new_blob_ids: &HashSet<BlobId>,
        blobs_dir: &PathBuf,
    ) -> Result<CommitId, anyhow::Error> {
    
        heartbeat(server_url).await.with_context(|| format!("Couldn't reach the server at {}", server_url.server_url))?;

        let meta_frame = CommitFrame::Meta(CommitMeta {
            message: message.clone(),
            workspace_name: workspace_name.clone(),
            parent: working_parent.clone(),
            merge: active_merge.as_ref().map(|active_merge| *active_merge.from_commit_id()),
            root_file_id: *new_root_file_id,
            renames: renames.clone(),
        });

        let mut frames = Vec::with_capacity(new_ancestries.len() + new_paths.len() + new_committed_files.len());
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

        let body = futures_util::stream::iter(std::iter::once(encode_commit_frame(meta_frame)).chain(blob_frames).chain(metadata_frames));

        let commit_url = server_url.extend(&["api", "v1", "commit"])?;
        debug!("commit(): commit_url: {}", commit_url.extended_server_url);

        Ok(match client()
            .post(commit_url.extended_server_url)
            .bearer_auth(&login_session.access_token)
            .header(reqwest::header::CONTENT_TYPE, CborEncoding::stream_content_type())
            .body(reqwest::Body::wrap_stream(body))
            .send_to_server().await?
            // Refusals, like files locked by someone else, say why
            .error_for_status_with_message().await?
            .json::<CommitId>().await {
                Ok(commit_id) => commit_id,
                Err(err) => {
                    error!("{:?}", err);
                    return Err(err.into());
                },
            })
    }
    
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;

    let login_session = ensure_fresh_session(&mut local_config, &workspace.server_url).await?;

    info!("opening workspace");
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let workspace_url = workspace.server_url.clone();

    let all_pending_files = get_workspace(&mut workspace_db).await?.pending_files().exec(&mut workspace_db).await?;
    if let Some(ActiveMerge::ResolvingMerge { .. }) = &*workspace.active_merge {
        return Err(anyhow::anyhow!("The merge must be resolved before it can be committed"));
    }
    // A merge commit has to contain the whole merge result
    if workspace.active_merge.is_some() && all_pending_files.iter().any(|pending_file| !pending_file.to_be_committed) {
        return Err(anyhow::anyhow!("A merge can only be committed when all pending changes are marked to be committed"));
    }
    let pending_files = PendingFile::select_for_commit(&PendingFile::flatten(workspace.merged_files(), &all_pending_files));
    if pending_files.is_empty() && !all_pending_files.is_empty() {
        return Err(anyhow::anyhow!("None of the pending changes are marked to be committed"));
    }
    let bearer_token = login_session.access_token.clone();
    info!("opening db");
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    if let Some(blocker) = workspace.working_parent.get_commit_blocker(&mut db).await? {
        return Err(anyhow::anyhow!(blocker));
    }

    let repository =  Repository::get_by_repository_id(&mut db, RepositoryId::default()).await?;

    info!("building commit");
    let creation_time = jiff::Timestamp::now();

    let new_root_file_id = FileId::new(&creation_time);
    let prev_root = Ancestry::get_working_root(&mut db, &workspace.working_parent).await?;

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
                    build_renamed_content(&mut db, &mut workspace_db, &prev_root, workspace_dir, &repository.blob_size, &blobs_dir, &creation_time, renamed_file_id, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_excluded_paths, &mut new_committed_files, &mut new_blob_ids, &mut written_blob_ids, &mut subtree_pull_forwards).await?;
                },
                PendingFileType::RenamedAndChanged { renamed_and_changed_file_id } => {
                    build_renamed_content(&mut db, &mut workspace_db, &prev_root, workspace_dir, &repository.blob_size, &blobs_dir, &creation_time, renamed_and_changed_file_id, pending_file, &mut new_file_ids, &mut new_leaf_paths, &mut new_excluded_paths, &mut new_committed_files, &mut new_blob_ids, &mut written_blob_ids, &mut subtree_pull_forwards).await?;
                },
                PendingFileType::Delete { .. } => {
                    new_excluded_paths.insert(pending_file.path.clone());
                },
            }
        }

        // Deletes rebuild their parent folders without them. A folder that's being renamed away isn't rebuilt,
        // since that would bring it back; its deleted contents are left out when the rest is pulled forward.
        let renamed_away = subtree_pull_forwards.iter().map(|(_, old_dir_path, _)| old_dir_path.as_str()).collect::<HashSet<_>>();
        for pending_file in &pending_files {
            if !matches!(pending_file.pending_file_type, PendingFileType::Delete { .. }) { continue; }
            if PendingFile::parent_paths(&pending_file.path).any(|parent_path| renamed_away.contains(parent_path)) { continue; }
            add_parent_path_to_new_file_ids(&creation_time, &mut new_file_ids, &pending_file.path)?;
        }

        let (mut new_ancestries, mut new_paths) = build_new_ancestries_and_paths(&new_file_ids, &creation_time);

        for (path, file_id) in &new_file_ids {
            if new_leaf_paths.contains(path) { continue; }
            new_committed_files.push(CommittedFile { file_id: *file_id, creation_time: creation_time.clone(), entry: toasty::Json(FileEntry::Directory), ..Default::default() });
        }

        if let Some(prev_root) = &prev_root {
            let new_paths = new_file_ids.keys().cloned().collect::<HashSet<_>>();
            let hierarchy = Ancestry::get_hierarcy(&mut db, prev_root, &new_paths).await?;
            for (path, old_ancestry) in &hierarchy {
                let new_dir_id = new_file_ids[path];
                add_old_children(&mut db, &mut new_ancestries, &creation_time, &old_ancestry.child_file_id, &new_dir_id, &new_excluded_paths).await?;
            }
        }

        for (old_dir_id, old_dir_path, new_dir_path) in &subtree_pull_forwards {
            pull_forward_renamed(&mut db, &creation_time, *old_dir_id, PathBuf::from(old_dir_path), PathBuf::from(new_dir_path), &new_excluded_paths, &new_leaf_paths, &mut new_file_ids, &mut new_ancestries, &mut new_paths, &mut new_committed_files).await?;
        }

        // Where each renamed item was in the parent commit, following any renamed folders it's in
        let pending_renames = PendingFile::renames(&pending_files);
        let mut renames = vec![];
        for path in pending_renames.keys() {
            renames.push(Rename { new_path: path.clone(), old_path: PendingFile::unrename(&mut db, path, &pending_renames).await? });
        }

        // Send new commit
        post_stream(
            &login_session,
            &workspace.server_url,
            &message,
            &workspace.name,
            &workspace.working_parent,
            &workspace.active_merge,
            &new_root_file_id,
            &renames,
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
    let committed_pending_files = match workspace.active_merge.is_some() {
        true => all_pending_files,
        false => pending_files,
    };
    let mut tx = workspace_db.transaction().await?;
    for pending_file in committed_pending_files {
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

pub async fn edit_commit_message(commit_id: &CommitId, message: &String, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    #[derive(Serialize)]
    struct EditCommitMessageArgs {
        commit_id: CommitId,
        message: String,
    }
    
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;

    client()
        .patch(workspace.server_url.extend(&["api", "v1", "commit", "message"])?.extended_server_url)
        .bearer_auth(&bearer_token)
        .json(&EditCommitMessageArgs { commit_id: *commit_id, message: message.clone() })
        .send_to_server().await?
        .error_for_status()?;

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    Ok(())
}

pub async fn delete_commit(commit_id: &CommitId, workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let bearer_token = ensure_fresh_session(&mut local_config, &workspace.server_url).await?.access_token;
    let mut db = open_and_update_db(&workspace.server_url, &bearer_token, workspace_dir).await?;

    if let Some(blocker) = commit_id.get_delete_blocker(&mut db).await? {
        return Err(anyhow::anyhow!(blocker));
    }
    if (*workspace.active_merge).as_ref().is_some_and(|active_merge| active_merge.from_commit_id() == commit_id) {
        return Err(anyhow::anyhow!("This commit is being merged from and cannot be deleted"));
    }

    let (moved_to, ignore_rules_folders) = if workspace.working_parent == Parent::Commit(*commit_id) {
        if workspace.active_merge.is_some() || PendingFile::has_any(&mut workspace_db).await? {
            return Err(anyhow::anyhow!("The workspace is on this commit, so its pending changes must be committed or undone before it can be deleted"));
        }
        let previous_parent = workspace.working_parent.get_surviving(&mut db, &HashSet::from([*commit_id]), &HashSet::new()).await?;
        let ignore_rules_folders = move_working_parent(&mut db, &mut workspace_db, &workspace.working_parent, previous_parent.clone(), workspace_dir).await?;
        (Some(previous_parent), ignore_rules_folders)
    } else {
        (None, vec![])
    };

    let commit_id_segment = commit_id.to_string();
    let result = async {
        client()
            .delete(workspace.server_url.extend(&["api", "v1", "commit", commit_id_segment.as_str()])?.extended_server_url)
            .bearer_auth(&bearer_token)
            .send_to_server().await?
            .error_for_status_with_message().await?;
        Ok::<(), anyhow::Error>(())
    }.await;

    if let Err(err) = result {
        // The commit's still there, so put the workspace back on it
        if let Some(moved_to) = moved_to {
            if let Err(restore_err) = move_working_parent(&mut db, &mut workspace_db, &moved_to, workspace.working_parent.clone(), workspace_dir).await {
                error!("Failed to move the workspace back to commit {:?} after failing to delete it: {restore_err}", commit_id);
            }
        }
        return Err(err);
    }

    download_db(&workspace.server_url, &bearer_token, workspace_dir).await?;
    refresh_ignored_folders(workspace_dir, ignore_rules_folders).await?;

    Ok(())
}