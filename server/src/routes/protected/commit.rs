use std::collections::HashSet;

use axum::{Json, Router, debug_handler, extract::{DefaultBodyLimit, Multipart, State}, response::IntoResponse, routing::post};
use common::{blobs_dir, db::{branch::Branch, commit::{Commit, CommitId}, onetomany::{branchcommits::{BranchCommits, BranchCommitsId}, branchparents::{BranchParents, Parent}}, op::commit::{CommitArgs, CommitArgsBuilder}, repository::{Repository, RepositoryId}}, pvcserror::PVCSError};
use object_store::{ObjectStoreExt, aws::AmazonS3};
use tokio::{sync::{mpsc, oneshot}, task::JoinSet};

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
    mut multipart: Multipart
) -> Result<impl IntoResponse, PVCSError> {
    //let _ = user(bearer.token()).await?;
    
    println!("Receiving Commmit");
    let db = &state.db;
    let rw = db.rw_transaction()?;
    let r = db.r_transaction()?;

    let commit_args = from_multipart(&mut multipart).await?;
    let creation_time = commit_args.creation_time.clone();

    // Check if there's a later commit
    let parent_branch = match &commit_args.parent {
        Parent::Branch(branch_id) => Branch::get(&r, branch_id)?.unwrap(),
        Parent::Commit(commit_id) => {
            let branch_commit = BranchCommits::get_from_commit_id(&r, commit_id)?.unwrap();
            Branch::get(&r, &branch_commit.branch_id)?.unwrap()
        },
    };

    if let Some(branch_parent) =  BranchParents::get(&r, &parent_branch.branch_id)? {
        if let Parent::Commit(parent_commit_id) = branch_parent.parent {
            if let Some(latest_commit) = &parent_branch.branch_id.get_latest_commit(&r)? {
                if latest_commit.commit_id != parent_commit_id {
                    return Err(PVCSError::CommitError("Branch has commits beyond given parent".to_owned()));
                }
            }
        }
    }    

    let repo = r.get().primary::<Repository>(RepositoryId::default())?.expect("Could not find repository");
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

    rw.insert(Commit {
        commit_id,
        creation_time: commit_args.creation_time,
        message: commit_args.message,
        root_file_id: commit_args.root_file_id,
        user_id: commit_args.user_id,
    })?;
    rw.insert(BranchCommits {
        branch_commits_id: BranchCommitsId::new(&creation_time),
        branch_id: parent_branch.branch_id,
        commit_id,
    })?;
    for ancestry in commit_args.new_ancestries {
        rw.insert(ancestry)?;
    }
    for file in commit_args.new_files {
        // TODO: validate file is within repository's blob size
        rw.insert(file)?;
    }

    // Bump commit count
    let mut updated_repo = repo.clone();
    updated_repo.commit_count += 1;
    rw.update(repo, updated_repo)?;

    rw.commit()?;

    Ok(Json(commit_id).into_response())
}

async fn s3_put(client: AmazonS3, prefix: Option<String>, new_blob: common::db::blob::Blob) -> Result<(), PVCSError> {
    let s3 = new_blob.blob_id.s3_path(&prefix);
    let path = object_store::path::Path::parse(s3)?;
    client.put(&path.clone(), new_blob.bytes.into()).await?;
    Ok(())
}

async fn from_multipart(multipart: &mut Multipart) -> Result<CommitArgs, PVCSError> {
    
    let mut builder = CommitArgsBuilder::default();
    let mut new_blobs = HashSet::new();
    let mut new_ancestries = vec![];
    let mut new_files = vec![];
    
    while let Some(field) = multipart.next_field().await? {
        let name = field.name().unwrap();
        tracing::trace!("CommitArgs::from_multipart(): Received multipart field \"{name}\"");
        match name {
            "message" => {
                let message = field.text().await?;
                builder = builder.message(message);
            },
            "user_id" => {
                let user_id = serde_json::from_str(&field.text().await?)?;
                builder = builder.user_id(user_id);
            },
            "creation_time" => {
                let creation_time = serde_json::from_str(&field.text().await?)?;
                builder = builder.creation_time(creation_time);
            },
            "parent" => {
                let parent = serde_json::from_str(&field.text().await?)?;
                builder = builder.parent(parent);
            },
            "merge" => {
                let merge = serde_json::from_str(&field.text().await?)?;
                builder = builder.merge(merge);
            },
            "root_file_id" => {
                let root_file_id = serde_json::from_str(&field.text().await?)?;
                builder = builder.root_file_id(root_file_id);
            }
            "new_blobs" => {
                let new_blob = serde_json::from_str(&field.text().await?)?;
                new_blobs.insert(new_blob);
            }
            "new_ancestries" => {
                let new_ancestry = serde_json::from_str(&field.text().await?)?;
                new_ancestries.push(new_ancestry);
            },
            "new_files" => {
                let new_file = serde_json::from_str(&field.text().await?)?;
                new_files.push(new_file);
            },
            _ => {}
        };
    };
    
    tracing::trace!("CommitArgs::from_multipart(): Received all fields");

    builder = builder.new_ancestries(new_ancestries);
    builder = builder.new_blobs(new_blobs);
    builder = builder.new_files(new_files);

    Ok(builder.build()?)
}