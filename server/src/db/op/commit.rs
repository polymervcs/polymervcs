use anyhow::anyhow;
use common::clientargs::{CommitArgs, CommitFrame, CommitMeta};
use dioxus::{fullstack::{CborEncoding, ChunkedByteStream, Encoding}, prelude::*};

use common::{
    auth::user::User, db::{
        blob::BlobId,
        branch::Branch,
        commit::{
            Commit,
            CommitId,
            DeletedCommit,
        },
        commitchange::CommitChange,
        committedfile::CommittedFile,
        diff::find_changes,
        filepath::FilePath,
        manytomany::ancestry::Ancestry,
        onetomany::{
            branchcommits::BranchCommits,
            branchparents::Parent,
        },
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
// spanned more than one read - see chunked_byte_stream_tests below for a reproduction. We carry
// a patch (see the workspace Cargo.toml's `[patch.crates-io]` and vendor/dioxus-fullstack-0.7.10)
// that makes it buffer across reads instead, so frames of any size decode correctly here.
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
    let mut commit_args = CommitArgs { message, workspace_name, parent, merge, root_file_id, renames, ..CommitArgs::default() };

    while let Some(frame) = next_frame(stream).await? {
        match frame {
            CommitFrame::Meta(_) => {
                return Err(HttpError::new(StatusCode::BAD_REQUEST, "A commit can only have one meta frame").into());
            },
            CommitFrame::Blob(blob) => {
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

// These drive the real `ChunkedByteStream` extractor over a real loopback TCP socket (bypassing
// auth/db/blob-storage), the same way `post_commit` receives it. They guard the patch applied in
// vendor/dioxus-fullstack-0.7.10 (see the workspace Cargo.toml's `[patch.crates-io]`): without
// it, `large_blob_frame_survives_real_tcp` fails after a couple of physical reads.
#[cfg(test)]
mod chunked_byte_stream_tests {
    use axum::{routing::post, Router};
    use bytes::Bytes;
    use common::db::blob::{Blob, BlobId};
    use dioxus::fullstack::encode_stream_frame;

    use super::*;

    // main installs the crypto provider that reqwest needs, which tests skip.
    fn client() -> reqwest::Client {
        common::install_crypto_provider();
        reqwest::Client::new()
    }

    async fn spawn_echo_server() -> std::net::SocketAddr {
        async fn echo(mut stream: ChunkedByteStream) -> String {
            let mut frame_count = 0usize;
            let mut byte_count = 0usize;

            loop {
                match stream.next().await {
                    Some(Ok(bytes)) => {
                        byte_count += bytes.len();
                        match CborEncoding::decode::<CommitFrame>(bytes) {
                            Some(_) => frame_count += 1,
                            None => return format!("DECODE_ERROR after {frame_count} frames / {byte_count} bytes"),
                        }
                    },
                    Some(Err(err)) => return format!("STREAM_ERROR after {frame_count} frames / {byte_count} bytes: {err}"),
                    None => return format!("OK {frame_count} frames / {byte_count} bytes"),
                }
            }
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new().route("/echo", post(echo));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });
        addr
    }

    fn blob_frame(bytes: Vec<u8>) -> Bytes {
        commit_blob_frame(Blob { blob_id: BlobId::new(&bytes), bytes })
    }

    fn commit_blob_frame(blob: Blob) -> Bytes {
        encode_commit_frame(CommitFrame::Blob(blob))
    }

    fn meta_frame() -> Bytes {
        encode_commit_frame(CommitFrame::Meta(CommitMeta {
            message: String::new(),
            workspace_name: String::new(),
            parent: Parent::default(),
            merge: None,
            root_file_id: common::db::file::FileId::default(),
            renames: vec![],
        }))
    }

    fn encode_commit_frame(frame: CommitFrame) -> Bytes {
        let raw = CborEncoding::to_bytes(frame).expect("failed to CBOR-encode commit frame");
        encode_stream_frame::<Bytes, CborEncoding>(raw).expect("failed to frame commit frame")
    }

    // A single frame far larger than any plausible physical TCP read - before the patch, this
    // reliably failed after the first one or two reads.
    #[tokio::test]
    async fn large_blob_frame_survives_real_tcp() {
        let addr = spawn_echo_server().await;

        let framed = blob_frame(vec![0xABu8; 8 * 1024 * 1024]);
        let body = futures_util::stream::iter(vec![Ok::<_, std::io::Error>(framed)]);
        let response = client()
            .post(format!("http://{addr}/echo"))
            .header("Content-Type", CborEncoding::stream_content_type())
            .body(reqwest::Body::wrap_stream(body))
            .send().await.expect("request failed");

        let text = response.text().await.expect("failed to read response body");
        println!("large_blob_frame_survives_real_tcp: {text}");
        assert!(text.starts_with("OK "), "large blob frame did not survive real TCP chunking: {text}");
    }

    // Control: a frame small enough to arrive in a single physical read.
    #[tokio::test]
    async fn small_blob_frame_survives_real_tcp() {
        let addr = spawn_echo_server().await;

        let framed = blob_frame(vec![0xABu8; 64]);
        let body = futures_util::stream::iter(vec![Ok::<_, std::io::Error>(framed)]);
        let response = client()
            .post(format!("http://{addr}/echo"))
            .header("Content-Type", CborEncoding::stream_content_type())
            .body(reqwest::Body::wrap_stream(body))
            .send().await.expect("request failed");

        let text = response.text().await.expect("failed to read response body");
        println!("small_blob_frame_survives_real_tcp: {text}");
        assert!(text.starts_with("OK "), "small blob frame unexpectedly failed: {text}");
    }

    // The actual production path, end to end: a large blob committed as one `CommitFrame::Blob`,
    // decoded by the real `from_stream`.
    #[tokio::test]
    async fn large_blob_commit_via_from_stream() {
        async fn handler(mut stream: ChunkedByteStream) -> String {
            let meta = match read_meta(&mut stream).await {
                Ok(meta) => meta,
                Err(err) => return format!("ERROR: {err}"),
            };
            match from_stream(&mut stream, meta).await {
                Ok(args) => {
                    let total_bytes: usize = args.new_blobs.iter().map(|blob| blob.bytes.len()).sum();
                    format!("OK blobs={} total_bytes={total_bytes}", args.new_blobs.len())
                },
                Err(err) => format!("ERROR: {err}"),
            }
        }

        let listener = tokio::net::TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();
        let app = Router::new().route("/echo", post(handler));
        tokio::spawn(async move { axum::serve(listener, app).await.unwrap(); });

        let blob_bytes = vec![0xCDu8; 8 * 1024 * 1024];
        let framed = blob_frame(blob_bytes.clone());
        let body = futures_util::stream::iter(vec![Ok::<_, std::io::Error>(meta_frame()), Ok(framed)]);
        let response = client()
            .post(format!("http://{addr}/echo"))
            .header("Content-Type", CborEncoding::stream_content_type())
            .body(reqwest::Body::wrap_stream(body))
            .send().await.expect("request failed");

        let text = response.text().await.expect("failed to read response body");
        println!("large_blob_commit_via_from_stream: {text}");
        assert_eq!(text, format!("OK blobs=1 total_bytes={}", blob_bytes.len()));
    }
}

#[cfg(test)]
mod delete_commit_tests {
    use std::collections::{HashMap, HashSet};

    use common::{client::{BranchParentDisplayData, CommitDisplayData, FindCommitsAndDisplayData}, db::{blobsize::BlobSize, branch::BranchId, file::FileId, onetomany::branchparents::BranchParents, repository::{Repository, RepositoryId}, user::UserId}, db_models};
    use toasty_driver_turso::Turso;

    use crate::db::op::sync::sync;

    use super::*;

    async fn create_branch(db: &mut toasty::Db, name: &str, parent: Option<Parent>) -> BranchId {
        let creation_time = jiff::Timestamp::now();
        let branch_id = BranchId::new(&creation_time);
        toasty::create!(Branch { branch_id, name, creation_time, user_id: UserId::default(), revision: 1 }).exec(db).await.unwrap();
        if let Some(parent) = parent {
            toasty::create!(BranchParents { branch_id, creation_time, parent, revision: 1 }).exec(db).await.unwrap();
        }
        branch_id
    }

    // They're all at the repository's starting revision, so a sync only sends them again if they've been edited.
    async fn create_commit(db: &mut toasty::Db, branch_id: BranchId, commit_id: CommitId, parent_commit_id: Option<CommitId>, merge_from_commit_id: Option<CommitId>) {
        let creation_time = jiff::Timestamp::now();
        toasty::create!(Commit { commit_id, creation_time, message: "", root_file_id: FileId::default(), user_id: UserId::default(), parent_commit_id, merge_from_commit_id, revision: 1 }).exec(db).await.unwrap();
        toasty::create!(BranchCommits { branch_id, commit_id, creation_time, revision: 1 }).exec(db).await.unwrap();
    }

    // What the GUI decides from, built from the same rows
    async fn display_data(db: &mut toasty::Db) -> FindCommitsAndDisplayData {
        let mut commits = vec![];
        for commit in Commit::all().exec(db).await.unwrap() {
            let branch = CommitId::get_branch(db, &commit.commit_id).await.unwrap().unwrap();
            commits.push(CommitDisplayData { commit, branch });
        }

        let mut branch_parents = HashMap::new();
        for branch_parent in BranchParents::all().exec(db).await.unwrap() {
            let branch = Branch::filter_by_branch_id(&branch_parent.branch_id).first().exec(db).await.unwrap().unwrap();
            let parent_branch = Branch::get_from_parent(db, &branch_parent.parent).await.unwrap().unwrap();
            branch_parents.insert(branch_parent.branch_id, BranchParentDisplayData { branch, parent_branch, parent: branch_parent.parent });
        }

        FindCommitsAndDisplayData { commits, branch_parents, ..Default::default() }
    }

    fn status(result: Result<(), anyhow::Error>) -> Option<StatusCode> {
        result.err().map(|err| err.downcast_ref::<HttpError>().expect("expected an HttpError").status)
    }

    #[tokio::test]
    async fn delete_commit_only_deletes_branch_tips_nothing_builds_on() {
        let mut db = toasty::Db::builder().models(db_models()).build(Turso::in_memory()).await.unwrap();
        db.push_schema().await.unwrap();
        toasty::create!(Repository {
            repository_id: RepositoryId::default(),
            name: "Repository",
            commit_count: 0,
            blob_size: BlobSize { min: 1, average: 2, max: 3 },
            revision: 1,
            pruned_revision: 0,
        }).exec(&mut db).await.unwrap();

        let main = create_branch(&mut db, "main", None).await;
        create_commit(&mut db, main, CommitId(1), None, None).await;
        create_commit(&mut db, main, CommitId(2), Some(CommitId(1)), None).await;
        create_branch(&mut db, "forked", Some(Parent::Commit(CommitId(2)))).await;
        let other = create_branch(&mut db, "other", Some(Parent::Branch(main))).await;
        create_commit(&mut db, other, CommitId(3), None, None).await;
        let merger = create_branch(&mut db, "merger", Some(Parent::Branch(main))).await;
        create_commit(&mut db, merger, CommitId(4), None, Some(CommitId(3))).await;

        let deletable_commit_ids = display_data(&mut db).await.deletable_commit_ids();
        assert_eq!(deletable_commit_ids, HashSet::from([CommitId(4)]));
        for commit_id in [CommitId(1), CommitId(2), CommitId(3), CommitId(4)] {
            assert_eq!(commit_id.get_delete_blocker(&mut db).await.unwrap().is_none(), deletable_commit_ids.contains(&commit_id), "{commit_id:?}");
        }

        // Not the latest on its branch, branched from, and merged from
        assert_eq!(status(delete_commit(&mut db, CommitId(1)).await), Some(StatusCode::CONFLICT));
        assert_eq!(status(delete_commit(&mut db, CommitId(2)).await), Some(StatusCode::CONFLICT));
        assert_eq!(status(delete_commit(&mut db, CommitId(3)).await), Some(StatusCode::CONFLICT));

        edit_commit_message(&mut db, CommitId(1), "Edited".to_string()).await.unwrap();
        edit_commit_message(&mut db, CommitId(4), "Edited".to_string()).await.unwrap();
        assert_eq!(status(delete_commit(&mut db, CommitId(4)).await), None);
        // Nothing merges from it any more
        assert_eq!(status(delete_commit(&mut db, CommitId(3)).await), None);

        for commit_id in [CommitId(3), CommitId(4)] {
            assert!(Commit::filter_by_commit_id(&commit_id).first().exec(&mut db).await.unwrap().is_none());
            assert!(BranchCommits::filter_by_commit_id(&commit_id).first().exec(&mut db).await.unwrap().is_none());
            assert!(DeletedCommit::filter_by_commit_id(&commit_id).first().exec(&mut db).await.unwrap().is_some());
        }

        // Only the deleted commits are reported, not the one whose message was edited
        let response = sync(&mut db, 1).await.unwrap();
        assert_eq!(response.deleted_commits.into_iter().collect::<HashSet<_>>(), HashSet::from([CommitId(3), CommitId(4)]));
        assert_eq!(response.commits.iter().map(|commit| commit.commit_id).collect::<Vec<_>>(), vec![CommitId(1)]);
    }
}

