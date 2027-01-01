use std::{collections::HashSet, path::Path};

use bytes::BytesMut;
use dioxus::{fullstack::{decode_stream_frame, CborEncoding}, prelude::*};
use futures_util::StreamExt;
use serde::Serialize;
use toasty::Db;
use tokio::sync::Mutex;

use crate::{MAX_BLOBS_PER_REQUEST, REQUEST_TIMEOUT, auth::validation::serverurl::ServerUrl, client::{ServerErrorMessage, transport::{SendToServer, client}}, clientargs::SyncResponse, db::{blob::{Blob, BlobId}, branch::Branch, commit::Commit, commitchange::{CommitChange, CommitChangeType}, committedfile::CommittedFile, file::FileEntry, lock::Lock, lockrule::LockRule, manytomany::{ancestry::Ancestry, lockruledestinations::LockRuleDestinations}, onetomany::{branchcommits::BranchCommits, branchparents::BranchParents}, repository::{Repository, RepositoryId}}, get_workspace, open_db, open_workspace_db, paths::{blobs_dir, check_path, db_dir, workspace_db_path}, workspace::{ignore::Ignore, manytomany::pendingfile::PendingFile, op::{pending::rebuild_pending, refreshignored::remove_ignored_pending}, workspace::Workspace}};

// One sync at a time: the database doesn't wait for another write, so the second would fail, and a sync that started
// earlier but finished later would put back what the other had moved on from.
static SYNCING: Mutex<()> = Mutex::const_new(());

pub async fn sync_db(server_url: &ServerUrl, bearer_token: &str, workspace_dir: &Path) -> Result<(), anyhow::Error> {
    let _syncing = SYNCING.lock().await;
    let mut db = open_or_create_db(workspace_dir).await?;

    let since_revision = match Repository::filter_by_repository_id(RepositoryId::ONLY).first().exec(&mut db).await? {
        Some(repository) => repository.revision,
        None => 0,
    };

    let mut response = request_sync(server_url, bearer_token, since_revision).await?;
    if response.full_resync {
        find_deleted_rows(&mut db, &mut response).await?;
    }

    let new_blob_ids = response.committed_files.iter()
        .filter_map(|committed_file| match &committed_file.entry.0 {
            FileEntry::File(blob_ids) => Some(blob_ids.iter().copied()),
            FileEntry::Directory => None,
        })
        .flatten()
        .collect::<HashSet<BlobId>>();

    // Blobs land before the db rows that reference them (which is what
    // advances the local `revision` this function's `since_revision` is
    // based on). If blob download failed after the db rows were already
    // applied, the client would look fully synced on the next call - since
    // its revision already caught up - and never retry the missing blob.
    download_blobs(server_url, bearer_token, workspace_dir, new_blob_ids).await?;
    recover_workspace(&mut db, workspace_dir, &response).await?;
    apply_sync_response(&mut db, response).await?;

    Ok(())
}

async fn find_deleted_rows(db: &mut Db, response: &mut SyncResponse) -> Result<(), anyhow::Error> {
    let sent_branches = response.branches.iter().map(|branch| branch.branch_id).collect::<HashSet<_>>();
    let sent_commits = response.commits.iter().map(|commit| commit.commit_id).collect::<HashSet<_>>();

    response.deleted_branches = Branch::all().exec(db).await?.into_iter()
        .map(|branch| branch.branch_id)
        .filter(|branch_id| !sent_branches.contains(branch_id))
        .collect();
    response.deleted_commits = Commit::all().exec(db).await?.into_iter()
        .map(|commit| commit.commit_id)
        .filter(|commit_id| !sent_commits.contains(commit_id))
        .collect();

    let sent_locks = response.locks.iter().map(|lock| lock.lock_id).collect::<HashSet<_>>();
    response.deleted_locks = Lock::all().exec(db).await?.into_iter()
        .map(|lock| lock.lock_id)
        .filter(|lock_id| !sent_locks.contains(lock_id))
        .collect();

    Ok(())
}

// Moves the workspace off a commit or branch this sync deletes, and out of a merge from a deleted commit,
// keeping its files as pending changes. It runs before the deleted rows go, since they say where the
// workspace falls back to, and so a recovery that fails is tried again by the next sync.
async fn recover_workspace(db: &mut Db, workspace_dir: &Path, response: &SyncResponse) -> Result<(), anyhow::Error> {
    if response.deleted_commits.is_empty() && response.deleted_branches.is_empty() { return Ok(()); }
    // The first sync comes before the workspace is created
    if !workspace_db_path(workspace_dir).try_exists()? { return Ok(()); }

    let deleted_commits = response.deleted_commits.iter().copied().collect::<HashSet<_>>();
    let deleted_branches = response.deleted_branches.iter().copied().collect::<HashSet<_>>();

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let working_parent = workspace.working_parent.get_surviving(db, &deleted_commits, &deleted_branches).await?;
    let is_moving = working_parent != workspace.working_parent;
    let is_merging_from_deleted = (*workspace.active_merge).as_ref().is_some_and(|active_merge| deleted_commits.contains(active_merge.from_commit_id()));

    // Nothing on disk is touched, so the merge's changes stay as pending changes
    if workspace.active_merge.is_some() && (is_moving || is_merging_from_deleted) {
        warn!("Dropping the workspace's merge, since a commit it depends on was deleted on the server");
        let pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
        let flattened = PendingFile::flatten(workspace.workspace_id, workspace.merged_files(), &pending_files);
        let mut tx = workspace_db.transaction().await?;
        for pending_file in pending_files {
            pending_file.delete().exec(&mut tx).await?;
        }
        for pending_file in flattened {
            toasty::create!(PendingFile {
                path: pending_file.path,
                pending_file_type: pending_file.pending_file_type,
                is_dir: pending_file.is_dir,
                to_be_committed: pending_file.to_be_committed,
                workspace_id: workspace.workspace_id,
            }).exec(&mut tx).await?;
        }
        // What the merge added that's ignored was tracked only by the merge, so it's untracked now, as it is when the
        // workspace moves and `rebuild_pending` adds what's on disk
        let pending_files = workspace.pending_files().exec(&mut tx).await?;
        remove_ignored_pending(&mut tx, &mut Ignore::new(workspace_dir), pending_files).await?;
        Workspace::update_by_workspace_id(workspace.workspace_id)
            .active_merge(Option::None)
            .exec(&mut tx)
            .await?;
        tx.commit().await?;
    }

    if is_moving {
        warn!("Moving the workspace from {:?}, which was deleted on the server, to {:?}", workspace.working_parent, working_parent);
        let old_root = Ancestry::get_working_root(db, &workspace.working_parent).await?.map(|root| root.child_file_id);
        let old_pending_files = workspace.pending_files().exec(&mut workspace_db).await?;
        Workspace::update_by_workspace_id(workspace.workspace_id)
            .working_parent(working_parent)
            .exec(&mut workspace_db)
            .await?;
        if let Err(err) = rebuild_pending(workspace_dir, old_root).await {
            // Puts the workspace back where it was, so the next sync, sent the same deletions, moves it again
            let mut tx = workspace_db.transaction().await?;
            PendingFile::all().delete().exec(&mut tx).await?;
            for pending_file in old_pending_files {
                toasty::create!(PendingFile {
                    path: pending_file.path,
                    pending_file_type: pending_file.pending_file_type,
                    is_dir: pending_file.is_dir,
                    to_be_committed: pending_file.to_be_committed,
                    workspace_id: workspace.workspace_id,
                }).exec(&mut tx).await?;
            }
            Workspace::update_by_workspace_id(workspace.workspace_id)
                .working_parent(workspace.working_parent.clone())
                .exec(&mut tx)
                .await?;
            tx.commit().await?;
            return Err(err);
        }
    }

    Ok(())
}

pub(crate) async fn download_blobs(server_url: &ServerUrl, bearer_token: &str, workspace_dir: &Path, blob_ids: HashSet<BlobId>) -> Result<(), anyhow::Error> {
    let blobs_dir = blobs_dir(workspace_dir);
    tokio::fs::create_dir_all(&blobs_dir).await?;

    let mut missing_blob_ids = Vec::new();
    for blob_id in blob_ids {
        if !blobs_dir.join(blob_id.path()).try_exists()? {
            missing_blob_ids.push(blob_id);
        }
    }

    let client = reqwest::Client::builder()
        .connect_timeout(REQUEST_TIMEOUT)
        .read_timeout(REQUEST_TIMEOUT)
        .build()?;
    for blob_ids in missing_blob_ids.chunks(MAX_BLOBS_PER_REQUEST) {
        download_blob_batch(&client, server_url, bearer_token, &blobs_dir, blob_ids).await?;
    }

    Ok(())
}

async fn download_blob_batch(client: &reqwest::Client, server_url: &ServerUrl, bearer_token: &str, blobs_dir: &Path, blob_ids: &[BlobId]) -> Result<(), anyhow::Error> {
    #[derive(Serialize)]
    struct BlobIdsArgs<'a> {
        blob_ids: &'a [BlobId],
    }

    let mut stream = client
        .post(server_url.extend(&["api", "v1", "blobs"])?.extended_server_url)
        .bearer_auth(bearer_token)
        .json(&BlobIdsArgs { blob_ids })
        .send_to_server().await?
        .error_for_status()?
        .bytes_stream();

    let mut remaining_blob_ids: HashSet<BlobId> = blob_ids.iter().copied().collect();
    let mut buf = BytesMut::new();
    while let Some(chunk) = stream.next().await {
        buf.extend_from_slice(&chunk?);
        while let Some(blob) = Blob::decode_frame(&mut buf)? {
            if !remaining_blob_ids.remove(&blob.blob_id) {
                return Err(anyhow::anyhow!("Received blob {} which wasn't requested, or was corrupted in transit", blob.blob_id));
            }
            debug!("Creating {:?} | Size: {}", blobs_dir.join(blob.blob_id.path()), blob.bytes.len());
            let blobs_dir = blobs_dir.to_path_buf();
            tokio::task::spawn_blocking(move || blob.write(&blobs_dir)).await??;
        }
    }

    if !buf.is_empty() {
        return Err(anyhow::anyhow!("The blob download ended partway through a blob"));
    }
    if !remaining_blob_ids.is_empty() {
        return Err(anyhow::anyhow!("The server is missing {} of the requested blobs", remaining_blob_ids.len()));
    }

    Ok(())
}

async fn open_or_create_db(workspace_dir: &Path) -> Result<toasty::Db, anyhow::Error> {
    tokio::fs::create_dir_all(db_dir(workspace_dir)).await?;
    open_db(workspace_dir).await
}

async fn request_sync(server_url: &ServerUrl, bearer_token: &str, since_revision: u64) -> Result<SyncResponse, anyhow::Error> {
    #[derive(Serialize)]
    struct SyncArgs {
        since_revision: u64,
    }

    let frame = client()
        .post(server_url.extend(&["api", "v1", "sync"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(bearer_token)
        .json(&SyncArgs { since_revision })
        .send_to_server().await?
        .error_for_status_with_message().await?
        .bytes().await?;

    decode_stream_frame::<SyncResponse, CborEncoding>(frame)
        .ok_or_else(|| anyhow::anyhow!("Failed to decode sync response"))
}

async fn apply_sync_response(db: &mut Db, response: SyncResponse) -> Result<(), anyhow::Error> {
    // Commit paths are written under the workspace folder, so none is taken from a server that didn't refuse it
    let change_paths = response.commit_changes.iter().flat_map(|commit_change| {
        let renamed_from = match &commit_change.change_type {
            CommitChangeType::Renamed { renamed_from: old_path } | CommitChangeType::RenamedAndChanged { renamed_and_changed_from: old_path } => Some(old_path),
            CommitChangeType::Added | CommitChangeType::Changed | CommitChangeType::Deleted => None,
        };
        std::iter::once(&commit_change.path).chain(renamed_from)
    });
    for path in response.committed_files.iter().map(|committed_file| &committed_file.path).chain(change_paths) {
        check_path(path).map_err(|err| anyhow::anyhow!("The server sent a commit no workspace can have: {err}"))?;
    }

    let mut tx = db.transaction().await?;
    {
        let repository = response.repository;
        Repository::upsert_by_repository_id(repository.repository_id)
            .name(repository.name)
            .commit_count(repository.commit_count)
            .blob_size(repository.blob_size)
            .revision(repository.revision)
            .pruned_revision(repository.pruned_revision)
        .exec(&mut tx).await?;
    
        for branch in response.branches {
            Branch::upsert_by_branch_id(branch.branch_id)
                .name(branch.name)
                .creation_time(branch.creation_time)
                .user_id(branch.user_id)
                .revision(branch.revision)
            .exec(&mut tx).await?;
        }

        for deleted_branch_id in response.deleted_branches {
            BranchCommits::filter_by_branch_id(deleted_branch_id).delete().exec(&mut tx).await?;
            BranchParents::filter_by_branch_id(deleted_branch_id).delete().exec(&mut tx).await?;
            Branch::filter_by_branch_id(deleted_branch_id).delete().exec(&mut tx).await?;
        }

        for commit in response.commits {
            Commit::upsert_by_commit_id(commit.commit_id)
                .root_file_id(commit.root_file_id)
                .message(commit.message)
                .creation_time(commit.creation_time)
                .user_id(commit.user_id)
                .parent_commit_id(commit.parent_commit_id)
                .merge_from_commit_id(commit.merge_from_commit_id)
                .revision(commit.revision)
            .exec(&mut tx).await?;
        }
    
        for branch_commit in response.branch_commits {
            BranchCommits::upsert_by_branch_id_and_commit_id(branch_commit.branch_id, branch_commit.commit_id)
                .creation_time(branch_commit.creation_time)
                .revision(branch_commit.revision)
            .exec(&mut tx).await?;
        }

        // The commit's files are left behind, as they are on the server
        for deleted_commit_id in response.deleted_commits {
            BranchCommits::filter_by_commit_id(deleted_commit_id).delete().exec(&mut tx).await?;
            CommitChange::filter_by_commit_id(deleted_commit_id).delete().exec(&mut tx).await?;
            Commit::filter_by_commit_id(deleted_commit_id).delete().exec(&mut tx).await?;
        }
    
        for branch_parent in response.branch_parents {
            BranchParents::upsert_by_branch_id(branch_parent.branch_id)
                .creation_time(branch_parent.creation_time)
                .revision(branch_parent.revision)
                .parent(branch_parent.parent)
            .exec(&mut tx).await?;
        }
    
        for committed_file in response.committed_files {
            CommittedFile::upsert_by_file_id(committed_file.file_id)
                .creation_time(committed_file.creation_time)
                .revision(committed_file.revision)
                .path(committed_file.path)
                .entry(committed_file.entry)
            .exec(&mut tx).await?;
        }
    
        for ancestry in response.ancestries {
            Ancestry::upsert_by_parent_file_id_and_child_file_id(ancestry.parent_file_id, ancestry.child_file_id)
                .creation_time(ancestry.creation_time)
                .revision(ancestry.revision)
            .exec(&mut tx).await?;
        }
    
        for commit_change in response.commit_changes {
            CommitChange::upsert_by_commit_id_and_path(commit_change.commit_id, commit_change.path)
                .change_type(commit_change.change_type)
                .is_dir(commit_change.is_dir)
                .revision(commit_change.revision)
            .exec(&mut tx).await?;
        }
    
        for deleted_lock_id in response.deleted_locks {
            Lock::filter_by_lock_id(deleted_lock_id).delete().exec(&mut tx).await?;
        }

        for lock in response.locks {
            Lock::upsert_by_lock_id(lock.lock_id)
                .file_path(lock.file_path)
                .destination_branch_id(lock.destination_branch_id)
                .holder_branch_id(lock.holder_branch_id)
                .holder_commit_id(lock.holder_commit_id)
                .lock_type(lock.lock_type)
                .user_id(lock.user_id)
                .workspace_id(lock.workspace_id)
                .creation_time(lock.creation_time)
                .revision(lock.revision)
            .exec(&mut tx).await?;
        }

        LockRuleDestinations::all().delete().exec(&mut tx).await?;
        LockRule::all().delete().exec(&mut tx).await?;
        for lock_rule in response.lock_rules {
            toasty::create!(LockRule {
                lock_rule_id: lock_rule.lock_rule_id,
                excluded_branches: lock_rule.excluded_branches,
                pattern: lock_rule.pattern,
            }).exec(&mut tx).await?;
        }
        for destination in response.lock_rule_destinations {
            toasty::create!(LockRuleDestinations {
                lock_rule_id: destination.lock_rule_id,
                branch_id: destination.branch_id,
            }).exec(&mut tx).await?;
        }
    }
    tx.commit().await?;    

    Ok(())
}

#[cfg(test)]
#[path = "../../../test/common/unit/client/syncdb.rs"]
mod tests;
