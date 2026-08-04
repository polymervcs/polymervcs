use std::collections::HashSet;

use axum::{Json, Router, debug_handler, extract::{DefaultBodyLimit, Multipart, State}, response::IntoResponse, routing::post};
use common::{blobs_dir, db::{blob::Blob, branch::Branch, commit::{Commit, CommitId}, committedfile::CommittedFile, datetime::DateTime, file::FileId, manytomany::ancestry::Ancestry, onetomany::{branchcommits::{BranchCommits, BranchCommitsId}, branchparents::{BranchParents, Parent}}, op::commit::*, path::FilePath, repository::{Repository, RepositoryId}, user::UserId}, pvcserror::PVCSError};
use object_store::{ObjectStoreExt, aws::AmazonS3};
use tokio::task::JoinSet;

use crate::AppState;

pub fn commit_router(state: AppState) -> Router<> {
    Router::new().route("/commit", post(post_commit))
        .layer(DefaultBodyLimit::disable())
        .with_state(state)

}

#[debug_handler]
async fn post_commit(
    //TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>,
    State(state): State<AppState>,
    multipart: Multipart
) -> Result<impl IntoResponse, PVCSError> {
    let res = post_commit_impl(state, multipart).await;
    if let Err(err) = &res {
        tracing::error!("{:?}", err);
    }
    res
}

async fn post_commit_impl(
    //TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>,
    state: AppState,
    mut multipart: Multipart
) -> Result<impl IntoResponse, PVCSError> {
    //let _ = user(bearer.token()).await?;

    tracing::info!("Receiving Commmit");
    let mut db = state.db.clone();

    let commit_args = from_multipart(&mut multipart).await?;

    let creation_time = commit_args.creation_time.clone();

    // Check if there's a later commit
    let parent_branch = match &commit_args.parent {
        Parent::Branch(branch_id) => Branch::get(&mut db, branch_id).await?.unwrap(),
        Parent::Commit(commit_id) => {
            let branch_commit = BranchCommits::get_from_commit_id(&mut db, commit_id).await?.unwrap();
            Branch::get(&mut db, &branch_commit.branch_id).await?.unwrap()
        },
    };

    if let Some(branch_parent) =  BranchParents::get(&mut db, &parent_branch.branch_id).await? {
        if let Parent::Commit(parent_commit_id) = branch_parent.parent.0 {
            if let Some(latest_commit) = parent_branch.branch_id.get_latest_commit(&mut db).await? {
                if latest_commit.commit_id != parent_commit_id {
                    return Err(PVCSError::CommitError("Branch has commits beyond given parent".to_owned()));
                }
            }
        }
    }

    let Some(repo) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(&mut db).await? else {
        return Err(PVCSError::RepositoryError("Could not find repository".to_owned()));
    };
    let commit_id = CommitId::new(repo.commit_count);

    match state.blob_storage {
        crate::BlobStorage::Local => {
            // TODO: Parallelize
            let blobs_dir = blobs_dir(&state.current_dir);
            for new_blob in commit_args.new_blobs {
                new_blob.write(&blobs_dir)?;
            }
        },
        crate::BlobStorage::S3 { client, prefix } => {
            let mut set: JoinSet<Result<(), PVCSError>> = JoinSet::new();

            for new_blob in commit_args.new_blobs {
                let client = client.clone();
                let prefix = prefix.clone();

                set.spawn(s3_put(client, prefix, new_blob));
            }

            println!("Join All len(): {}", set.len());
            set.join_all().await.into_iter().collect::<Result<Vec<_>, _>>()?;
        },
    }

    let mut tx = db.transaction().await?;

    tracing::info!("Inserting new Commmit");
    toasty::create!(Commit {
        commit_id,
        creation_time: commit_args.creation_time,
        message: commit_args.message,
        root_file_id: commit_args.root_file_id,
        user_id: commit_args.user_id,
    }).exec(&mut tx).await?;

    tracing::info!("Inserting new BranchCommit");
    toasty::create!(BranchCommits {
        branch_commits_id: BranchCommitsId::new(&creation_time),
        branch_id: parent_branch.branch_id,
        commit_id,
    }).exec(&mut tx).await?;

    tracing::info!("Inserting new Ancestries");
    for ancestry in commit_args.new_ancestries {
        tracing::info!("Inserting {:?}", &ancestry);
        toasty::create!(Ancestry {
            parent_file_id: ancestry.parent_file_id,
            child_file_id: ancestry.child_file_id,
        }).exec(&mut tx).await?;
    }

    tracing::info!("Inserting new CommittedFiles");
    for file in commit_args.new_files {
        // TODO: validate file is within repository's blob size
        toasty::create!(CommittedFile {
            file_id: file.file_id,
            entry: file.entry,
        }).exec(&mut tx).await?;
    }

    tracing::info!("Inserting new Paths");
    for path in commit_args.new_paths {
        toasty::create!(FilePath {
            file_id: path.file_id,
            file_path: path.file_path,
        }).exec(&mut tx).await?;
    }

    tracing::info!("Bumping commit count");
    Repository::update_by_repository_id(RepositoryId::default())
        .commit_count(repo.commit_count + 1)
        .last_updated_time(DateTime(jiff::Timestamp::now()))
        .exec(&mut tx)
        .await?;

    tracing::info!("Committing to database");
    tx.commit().await?;

    Ok(Json(commit_id).into_response())
}

async fn s3_put(client: AmazonS3, prefix: Option<String>, new_blob: common::db::blob::Blob) -> Result<(), PVCSError> {
    let s3 = new_blob.blob_id.s3_path(&prefix);
    let path = object_store::path::Path::parse(s3)?;
    client.put(&path.clone(), new_blob.bytes.into()).await?;
    Ok(())
}

#[derive(Debug, Default)]
pub struct CommitArgs {
    pub message: String,
    pub user_id: UserId,
    pub creation_time: DateTime,
    pub parent: Parent,
    pub merge: Option<CommitId>,
    pub root_file_id: FileId,
    pub new_blobs: HashSet<Blob>,
    pub new_ancestries: Vec<Ancestry>,
    pub new_files: Vec<CommittedFile>,
    pub new_paths: Vec<FilePath>,
}

async fn from_multipart(multipart: &mut Multipart) -> Result<CommitArgs, PVCSError> {
    let mut commit_args = CommitArgs::default();

    while let Some(field) = multipart.next_field().await? {
        let name_str = field.name().unwrap();
        let name = String::from(name_str);
        tracing::trace!("CommitArgs::from_multipart(): Received multipart field \"{}\"", name);
        match name_str {
            COMMIT_ARGS_MESSAGE => {
                commit_args.message = field.text().await?;
            },
            COMMIT_ARGS_USER_ID => {
                commit_args.user_id = serde_json::from_str(&field.text().await?)?;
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
                tracing::error!("CommitArgs::from_multipart(): Received unknown part \"{}\"", name);
            }
        };
        tracing::trace!("CommitArgs::from_multipart(): Processed multipart field \"{}\"", name);
    };

    tracing::trace!("CommitArgs::from_multipart(): Received all fields");

    Ok(commit_args)
}
