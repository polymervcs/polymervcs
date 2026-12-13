use anyhow::anyhow;
use common::clientargs::{CommitArgs, CommitFrame, CommitMeta};
use dioxus::{fullstack::{CborEncoding, ChunkedByteStream, Encoding}, prelude::*};

use common::{
    auth::user::User, db::{
        blob::{BlobId, MAX_BLOB_LEN},
        branch::Branch,
        commit::{
            Commit,
            CommitId,
            DeletedCommit,
        },
        commitchange::CommitChange,
        committedfile::CommittedFile,
        diff::{find_changes, find_name_collisions},
        filepath::FilePath,
        manytomany::ancestry::Ancestry,
        onetomany::branchcommits::BranchCommits,
        user::UserId,
    },
};
use crate::db::op::{lock::apply_commit_locks, revision::bump_revision};

pub async fn get_commit_creator(db: &mut dyn toasty::Executor, commit_id: &CommitId) -> Result<Option<UserId>, anyhow::Error> {
    Ok(Commit::filter_by_commit_id(commit_id).first().exec(db).await?.map(|commit| commit.user_id))
}

pub async fn edit_commit_message(db: &mut dyn toasty::Executor, commit_id: CommitId, message: String) -> Result<(), anyhow::Error> {
    let mut tx = db.transaction().await?;
    {
        let revision = bump_revision(&mut tx).await?.revision;

        if Commit::filter_by_commit_id(&commit_id).first().exec(&mut tx).await?.is_none() {
            return Err(anyhow::anyhow!("Commit {:?} does not exist", commit_id));
        }

        Commit::update_by_commit_id(commit_id).message(message).revision(revision).exec(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

// The DeletedCommit entry is how a client's delta sync learns the commit is gone (see op::sync::sync).
// The commit's files and blobs stay, since blobs are shared by content with other commits and sync has
// no way to remove rows from clients.
pub async fn delete_commit(db: &mut dyn toasty::Executor, commit_id: CommitId) -> Result<(), anyhow::Error> {
    let mut tx = db.transaction().await?;
    {
        let revision = bump_revision(&mut tx).await?.revision;

        if Commit::filter_by_commit_id(&commit_id).first().exec(&mut tx).await?.is_none() {
            return Err(anyhow::anyhow!("Commit {:?} does not exist", commit_id));
        }

        if let Some(blocker) = commit_id.get_delete_blocker(&mut tx).await? {
            return Err(HttpError::new(StatusCode::CONFLICT, blocker).into());
        }

        BranchCommits::filter_by_commit_id(&commit_id).delete().exec(&mut tx).await?;
        CommitChange::filter_by_commit_id(&commit_id).delete().exec(&mut tx).await?;
        Commit::filter_by_commit_id(&commit_id).delete().exec(&mut tx).await?;
        toasty::create!(DeletedCommit {
            commit_id,
            time: jiff::Timestamp::now(),
            revision,
        }).exec(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

// `ChunkedByteStream` (`Streaming<Bytes, CborEncoding>`) decodes each length-prefixed frame's
// payload as a `Bytes` value - so each `Bytes` we get back is the raw, un-framed CBOR encoding
// of one `CommitFrame`, which we decode ourselves below.
//
// dioxus-fullstack 0.7.10's own decoder only looked for a frame within whatever bytes a single
// physical network read handed it, silently corrupting any frame (e.g. a large blob) whose bytes
// spanned more than one read (see `frames_split_across_reads_are_put_back_together` below). We carry
// a patch (see the workspace Cargo.toml's `[patch.crates-io]` and vendor/dioxus-fullstack-0.7.10)
// that makes it buffer across reads instead. The patch also refuses a frame over `MAX_REQUEST_FRAME_LEN` (64 MiB)
// as soon as its header arrives, so a client can't make the server buffer without limit.
async fn next_frame(stream: &mut ChunkedByteStream) -> Result<Option<CommitFrame>, anyhow::Error> {
    let Some(chunk) = stream.next().await else { return Ok(None); };
    let chunk = chunk.map_err(|err| anyhow!("Failed to read commit stream: {err}"))?;
    let frame = CborEncoding::decode::<CommitFrame>(chunk)
        .ok_or_else(|| anyhow!("Failed to decode commit frame"))?;

    trace!("CommitArgs::from_stream(): Received commit frame");

    Ok(Some(frame))
}

pub async fn read_meta(stream: &mut ChunkedByteStream) -> Result<CommitMeta, anyhow::Error> {
    match next_frame(stream).await? {
        Some(CommitFrame::Meta(meta)) => Ok(meta),
        _ => Err(HttpError::new(StatusCode::BAD_REQUEST, "A commit must start with its meta frame").into()),
    }
}

pub async fn from_stream(stream: &mut ChunkedByteStream, meta: CommitMeta) -> Result<CommitArgs, anyhow::Error> {
    let CommitMeta { message, workspace_name, parent, merge, root_file_id, renames } = meta;
    // Every client that syncs the commit writes its paths under its workspace folder
    let check_path = |path: &str| FilePath::check_path(path).map_err(|err| anyhow::Error::from(HttpError::new(StatusCode::BAD_REQUEST, err.to_string())));
    for rename in &renames {
        check_path(&rename.new_path)?;
        check_path(&rename.old_path)?;
    }
    let mut commit_args = CommitArgs { message, workspace_name, parent, merge, root_file_id, renames, ..CommitArgs::default() };

    while let Some(frame) = next_frame(stream).await? {
        match frame {
            CommitFrame::Meta(_) => {
                return Err(HttpError::new(StatusCode::BAD_REQUEST, "A commit can only have one meta frame").into());
            },
            CommitFrame::Blob(blob) => {
                // Clients refuse to download a bigger blob (see `Blob::decode_frame`), so storing one would break the
                // repository for everyone. Checked before hashing, which would be wasted on it.
                if blob.bytes.len() > MAX_BLOB_LEN {
                    return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("Blob {} is {} bytes, but a blob is at most {MAX_BLOB_LEN} bytes", blob.blob_id, blob.bytes.len())).into());
                }
                if BlobId::new(&blob.bytes) != blob.blob_id {
                    return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("Blob {} doesn't match its contents", blob.blob_id)).into());
                }
                commit_args.new_blobs.insert(blob);
            },
            CommitFrame::Ancestry(ancestry) => {
                commit_args.new_ancestries.push(ancestry);
            },
            CommitFrame::File(file) => {
                commit_args.new_files.push(file);
            },
            CommitFrame::Path(path) => {
                check_path(&path.path)?;
                commit_args.new_paths.push(path);
            },
        };
    }

    trace!("CommitArgs::from_stream(): Received all frames");

    Ok(commit_args)
}

// The transactional half of what used to be post_commit_impl: creates the Commit,
// BranchCommits, Ancestry, CommittedFile and FilePath rows for a new commit and bumps the
// repository's commit_count. Callers must write commit_args.new_blobs to blob storage
// beforehand (see api::protected::commit::post_commit) - this function never reads that field.
pub async fn create_commit(db: &mut toasty::Db, user: User, commit_args: CommitArgs) -> Result<CommitId, anyhow::Error> {
    let mut tx = db.transaction().await?;
    let commit_id = {
        let mut repo = bump_revision(&mut tx).await?;
        let revision = repo.revision;
        let commit_id = CommitId::new(repo.commit_count);

        let Some(parent_branch) = Branch::get_from_parent(&mut tx, &commit_args.parent).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The commit's parent no longer exists").into());
        };

        // Check if there's a later commit on that branch
        if let Some(blocker) = commit_args.parent.get_commit_blocker(&mut tx).await? {
            return Err(HttpError::new(StatusCode::CONFLICT, blocker).into());
        }

        let parent_commit_id = commit_args.parent.get_commit_id(&mut tx).await?;

        if let Some(merge_from_commit_id) = &commit_args.merge {
            if Commit::filter_by_commit_id(merge_from_commit_id).first().exec(&mut tx).await?.is_none() {
                return Err(anyhow!("Merge commit {:?} does not exist", merge_from_commit_id));
            }
        }

        // Stamped here rather than by the client so that displayed times don't depend on client clocks
        let creation_time = jiff::Timestamp::now();

        let commit = toasty::create!(Commit {
            commit_id,
            creation_time,
            revision,
            message: commit_args.message,
            root_file_id: commit_args.root_file_id,
            user_id: user.id,
            parent_commit_id,
            merge_from_commit_id: commit_args.merge,
        }).exec(&mut tx).await?;

        toasty::create!(BranchCommits {
            branch_id: parent_branch.branch_id,
            commit_id,
            creation_time,
            revision,
        }).exec(&mut tx).await?;

        for ancestry in commit_args.new_ancestries {
            toasty::create!(Ancestry {
                creation_time,
                revision,
                parent_file_id: ancestry.parent_file_id,
                child_file_id: ancestry.child_file_id,
            }).exec(&mut tx).await?;
        }

        for file in commit_args.new_files {
            // TODO: validate file is within repository's blob size
            toasty::create!(CommittedFile {
                creation_time,
                revision,
                file_id: file.file_id,
                entry: file.entry,
            }).exec(&mut tx).await?;
        }

        for path in commit_args.new_paths {
            toasty::create!(FilePath {
                creation_time,
                revision,
                file_id: path.file_id,
                path: path.path,
            }).exec(&mut tx).await?;
        }

        let parent_root_file_id = match parent_commit_id {
            Some(parent_commit_id) => match Commit::filter_by_commit_id(&parent_commit_id).first().exec(&mut tx).await? {
                Some(parent_commit) => Some(parent_commit.root_file_id),
                None => return Err(anyhow!("Commit {:?} does not exist", parent_commit_id)),
            },
            None => None,
        };
        // A workspace on a system that reads both names as one could only write one of them. Merges are refused the
        // same way, when their sides add such names.
        if let Some((path, other_path)) = find_name_collisions(&mut tx, parent_root_file_id, Some(commit_args.root_file_id)).await?.into_iter().next() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, format!("{path:?} and {other_path:?} can't both be in a commit: some systems read them as one name")).into());
        }

        let changes = find_changes(&mut tx, parent_root_file_id, Some(commit_args.root_file_id), &commit_args.renames).await?;
        for commit_change in CommitChange::from_tree_changes(commit_id, revision, changes) {
            toasty::create!(CommitChange {
                commit_id: commit_change.commit_id,
                path: commit_change.path,
                change_type: commit_change.change_type,
                is_dir: commit_change.is_dir,
                revision: commit_change.revision,
            }).exec(&mut tx).await?;
        }

        apply_commit_locks(&mut tx, &user.id, &commit_args.workspace_name, &parent_branch, &commit, parent_root_file_id, revision).await?;

        toasty::update!(repo {
            commit_count: repo.commit_count + 1,
        }).exec(&mut tx).await?;

        commit_id
    };
    tx.commit().await?;

    Ok(commit_id)
}

#[cfg(test)]
#[path = "../../../../test/server/unit/db/op/commit.rs"]
mod tests;
