use std::collections::HashSet;

use anyhow::anyhow;
use axum::extract::Multipart;
use dioxus::prelude::*;

use common::{
    auth::user::User, client::commit::{
        COMMIT_ARGS_CREATION_TIME, COMMIT_ARGS_MERGE, COMMIT_ARGS_MESSAGE, COMMIT_ARGS_NEW_ANCESTRIES, COMMIT_ARGS_NEW_BLOBS, COMMIT_ARGS_NEW_FILES, COMMIT_ARGS_NEW_PATHS, COMMIT_ARGS_PARENT, COMMIT_ARGS_ROOT_FILE_ID,
    }, db::{
        blob::Blob,
        branch::Branch,
        commit::{
            Commit,
            CommitId,
            EditedCommit,
        },
        committedfile::CommittedFile,
        file::FileId,
        filepath::FilePath,
        manytomany::ancestry::Ancestry,
        onetomany::{
            branchcommits::BranchCommits,
            branchparents::Parent,
        },
        repository::{
            Repository,
            RepositoryId,
        },
    }, pvcserror::PVCSError,
};
use serde::{Deserialize, Serialize};
use crate::db::op::lastupdated::touch_last_updated;

// The hook every commit-message edit path should go through: editing the message doesn't
// touch creation_time, so without this log entry a client whose delta sync only looks at
// creation_time would never see the new message (see op::sync::sync).
pub async fn edit_commit_message(db: &mut dyn toasty::Executor, commit_id: CommitId, message: String) -> Result<(), PVCSError> {
    if Commit::filter_by_commit_id(&commit_id).first().exec(db).await?.is_none() {
        return Err(PVCSError::FindError(format!("Commit {:?} does not exist", commit_id)));
    }

    let mut tx = db.transaction().await?;
    {
        Commit::update_by_commit_id(commit_id).message(message).exec(&mut tx).await?;
        EditedCommit::upsert_by_commit_id(commit_id).time(jiff::Timestamp::now()).exec(&mut tx).await?;
        touch_last_updated(&mut tx).await?;
    }
    tx.commit().await?;
    Ok(())
}

// Everything below is carried over from the now-dead server/src/api/protected/commit.rs
// (disconnected from the module tree since the "Server backend rework" commit, see git log).
// It's unused today, but kept here - rather than deleted - so commit creation can be wired
// back up against a live protected endpoint (see rename_branch/edit_commit_message above and
// patch_branch_name/patch_commit_message in server/src/api/protected/ for the current
// endpoint pattern) without having to reconstruct this from history.

#[derive(Debug, Default, Serialize, Deserialize, Clone)]
pub struct CommitArgs {
    pub message: String,
    pub creation_time: jiff::Timestamp,
    pub parent: Parent,
    pub merge: Option<CommitId>,
    pub root_file_id: FileId,
    pub new_blobs: HashSet<Blob>,
    pub new_ancestries: Vec<Ancestry>,
    pub new_files: Vec<CommittedFile>,
    pub new_paths: Vec<FilePath>,
}

// Parses the multipart form a client posts for a new commit (fields named by the
// COMMIT_ARGS_* constants above) into CommitArgs. `new_blobs` still needs to be written to
// whatever blob storage the server is using (local disk via db::blob::Blob::write, or S3 -
// see write_new_blob_s3 below) before calling create_commit; that dispatch is
// storage-backend-specific and belongs in the server endpoint, not here.
pub async fn from_multipart(multipart: &mut Multipart) -> Result<CommitArgs, PVCSError> {
    let mut commit_args = CommitArgs::default();

    while let Some(field) = multipart.next_field().await? {
        let name_str = field.name().unwrap();
        let name = String::from(name_str);
        trace!("CommitArgs::from_multipart(): Received multipart field \"{}\"", name);
        match name_str {
            COMMIT_ARGS_MESSAGE => {
                commit_args.message = field.text().await?;
            },
            COMMIT_ARGS_CREATION_TIME => {
                commit_args.creation_time = serde_json::from_str(&field.text().await?)?;
            },
            COMMIT_ARGS_PARENT => {
                commit_args.parent = serde_json::from_str(&field.text().await?)?;
            },
            COMMIT_ARGS_MERGE => {
                commit_args.merge = serde_json::from_str(&field.text().await?)?;
            },
            COMMIT_ARGS_ROOT_FILE_ID => {
                commit_args.root_file_id = serde_json::from_str(&field.text().await?)?;
            }
            COMMIT_ARGS_NEW_BLOBS => {
                commit_args.new_blobs.insert(serde_json::from_str(&field.text().await?)?);
            }
            COMMIT_ARGS_NEW_ANCESTRIES => {
                commit_args.new_ancestries.push(serde_json::from_str(&field.text().await?)?);
            },
            COMMIT_ARGS_NEW_FILES => {
                commit_args.new_files.push(serde_json::from_str(&field.text().await?)?);
            },
            COMMIT_ARGS_NEW_PATHS => {
                commit_args.new_paths.push(serde_json::from_str(&field.text().await?)?);
            }
            _ => {
                error!("CommitArgs::from_multipart(): Received unknown part \"{}\"", name);
            }
        };
        trace!("CommitArgs::from_multipart(): Processed multipart field \"{}\"", name);
    };

    trace!("CommitArgs::from_multipart(): Received all fields");

    Ok(commit_args)
}

pub async fn write_new_blob_s3(client: &object_store::aws::AmazonS3, prefix: &Option<String>, new_blob: &Blob) -> Result<(), PVCSError> {
    use object_store::ObjectStoreExt;

    let path = object_store::path::Path::parse(new_blob.blob_id.s3_path(prefix))?;
    client.put(&path, new_blob.bytes.clone().into()).await?;
    Ok(())
}

// The transactional half of what used to be post_commit_impl: creates the Commit,
// BranchCommits, Ancestry, CommittedFile and FilePath rows for a new commit and bumps the
// repository's commit_count. Callers must write commit_args.new_blobs to blob storage
// beforehand (see from_multipart's doc comment) - this function never reads that field.
pub async fn create_commit(db: &mut toasty::Db, user: User, commit_args: CommitArgs) -> Result<CommitId, anyhow::Error> {
    let creation_time = commit_args.creation_time.clone();
    let Some(mut repo) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(db).await? else {
        return Err(anyhow!("Could not find repository".to_owned()));
    };

    let last_updated_time = repo.last_updated_time;

    // Check if there's a later commit on that branch
    let parent_branch = match &commit_args.parent {
        Parent::Branch(branch_id) => Branch::filter_by_branch_id(branch_id).first().exec(db).await?.unwrap(),
        Parent::Commit(commit_id) => {
            let branch_commit = BranchCommits::filter_by_commit_id(commit_id).first().exec(db).await?.unwrap();
            branch_commit.branch().exec(db).await?
        },
    };

    if let Some(branch_parent) = parent_branch.branch_parent().exec(db).await? {
        if let Parent::Commit(parent_commit_id) = branch_parent.parent.0 {
            if let Some(latest_commit) = parent_branch.branch_id.get_latest_commit(db).await? {
                if latest_commit.commit_id != parent_commit_id {
                    return Err(anyhow!("Branch has commits beyond given parent".to_owned()));
                }
            }
        }
    }

    let commit_id = CommitId::new(repo.commit_count);

    let mut tx = db.transaction().await?;
    {
        toasty::create!(Commit {
            commit_id,
            creation_time: commit_args.creation_time,
            message: commit_args.message,
            root_file_id: commit_args.root_file_id,
            user_id: user.id,
        }).exec(&mut tx).await?;

        toasty::create!(BranchCommits {
            branch_id: parent_branch.branch_id,
            commit_id,
            creation_time,
        }).exec(&mut tx).await?;

        for ancestry in commit_args.new_ancestries {
            toasty::create!(Ancestry {
                parent_file_id: ancestry.parent_file_id,
                child_file_id: ancestry.child_file_id,
            }).exec(&mut tx).await?;
        }

        for file in commit_args.new_files {
            // TODO: validate file is within repository's blob size
            toasty::create!(CommittedFile {
                file_id: file.file_id,
                entry: file.entry,
            }).exec(&mut tx).await?;
        }

        for path in commit_args.new_paths {
            toasty::create!(FilePath {
                file_id: path.file_id,
                file_path: path.file_path,
            }).exec(&mut tx).await?;
        }

        toasty::update!(repo {
            commit_count: repo.commit_count + 1,
        }).exec(&mut tx).await?;

        if creation_time > last_updated_time {
            toasty::update!(repo {
                last_updated_time: creation_time
            }).exec(&mut tx).await?;
        }        
    }
    tx.commit().await?;

    Ok(commit_id)
}
