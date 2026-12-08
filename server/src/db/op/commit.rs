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
        diff::find_changes,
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

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use bytes::Bytes;
    use common::db::{blob::Blob, branch::BranchId, file::FileId, onetomany::branchparents::Parent};
    use dioxus::fullstack::{
        MAX_REQUEST_FRAME_LEN, StreamingError,
        axum::{body::Body, extract::{FromRequest, Request}},
        encode_stream_frame,
    };
    use futures_util::{StreamExt, stream};

    use super::*;

    /// The size of the network reads a test upload arrives in, unless a test picks another.
    const READ_LEN: usize = 64 * 1024;

    /// A commit upload as `post_commit` gets it, through the same request decoder: `body` arrives in reads of
    /// `read_len` bytes, then ends, or if `ends` is false, the client goes quiet without ending it.
    async fn upload(body: &[u8], read_len: usize, ends: bool) -> ChunkedByteStream {
        let reads: Vec<Result<Bytes, std::io::Error>> = body.chunks(read_len).map(|read| Ok(Bytes::copy_from_slice(read))).collect();
        let reads = stream::iter(reads);
        let body = if ends { Body::from_stream(reads) } else { Body::from_stream(reads.chain(stream::pending())) };
        let request = Request::builder()
            .header("content-type", CborEncoding::stream_content_type())
            .body(body)
            .expect("a request");
        ChunkedByteStream::from_request(request, &()).await.expect("a commit stream")
    }

    /// The bytes a client sends for `frames`, made the way `encode_commit_frame` (`common/src/client/commit.rs`)
    /// makes them: each frame's CBOR, as a CBOR byte string in a stream frame.
    fn encode(frames: Vec<CommitFrame>) -> Vec<u8> {
        let mut body = Vec::new();
        for frame in frames {
            let raw = CborEncoding::to_bytes(frame).expect("a frame encodes");
            body.extend_from_slice(&encode_stream_frame::<Bytes, CborEncoding>(raw).expect("a frame encodes"));
        }
        body
    }

    fn meta() -> CommitMeta {
        CommitMeta {
            message: "A commit".to_owned(),
            workspace_name: "workspace".to_owned(),
            parent: Parent::Branch(BranchId::default()),
            merge: None,
            root_file_id: FileId::default(),
            renames: Vec::new(),
        }
    }

    /// What `post_commit` reads from an upload of a meta frame followed by `frames`, arriving in reads of `read_len`.
    async fn read_commit(frames: Vec<CommitFrame>, read_len: usize) -> Result<CommitArgs, anyhow::Error> {
        let body = encode([CommitFrame::Meta(meta())].into_iter().chain(frames).collect());
        let mut stream = upload(&body, read_len, true).await;
        let meta = read_meta(&mut stream).await?;
        from_stream(&mut stream, meta).await
    }

    fn blob(bytes: Vec<u8>) -> Blob {
        Blob { blob_id: BlobId::new(&bytes), bytes }
    }

    /// The status and message of a refused commit.
    fn refusal(result: Result<CommitArgs, anyhow::Error>) -> (StatusCode, String) {
        let err = result.expect_err("refused");
        let err = err.downcast_ref::<HttpError>().unwrap_or_else(|| panic!("not an HttpError: {err:#}"));
        (err.status, err.message.clone().unwrap_or_default())
    }

    /// Frames whose headers and payloads are split across reads are put back together (the first fix in the
    /// workspace's dioxus-fullstack patch).
    #[tokio::test]
    async fn frames_split_across_reads_are_put_back_together() -> Result<(), anyhow::Error> {
        let blobs: Vec<Blob> = ["a", "", "a longer blob than the others"].map(|bytes| blob(bytes.into())).into();
        let commit_args = read_commit(blobs.iter().cloned().map(CommitFrame::Blob).collect(), 3).await?;
        assert_eq!(commit_args.message, "A commit");
        assert_eq!(commit_args.new_blobs, blobs.into_iter().collect());
        Ok(())
    }

    /// The largest blob, in bytes that CBOR encodes worst (two bytes each), fits in a frame, so the request decoder's
    /// `MAX_REQUEST_FRAME_LEN` and `MAX_BLOB_LEN` agree.
    #[tokio::test]
    async fn the_largest_blob_is_accepted() -> Result<(), anyhow::Error> {
        let largest = blob(vec![0xff; MAX_BLOB_LEN]);
        let commit_args = read_commit(vec![CommitFrame::Blob(largest.clone())], READ_LEN).await?;
        assert!(commit_args.new_blobs.len() == 1 && commit_args.new_blobs.contains(&largest), "the blob wasn't kept");
        Ok(())
    }

    #[tokio::test]
    async fn a_blob_bigger_than_clients_download_is_refused() {
        let too_big = blob(vec![0; MAX_BLOB_LEN + 1]);
        let message = format!("Blob {} is 16777217 bytes, but a blob is at most 16777216 bytes", too_big.blob_id);
        let refused = refusal(read_commit(vec![CommitFrame::Blob(too_big)], READ_LEN).await);
        assert_eq!(refused, (StatusCode::BAD_REQUEST, message));
    }

    #[tokio::test]
    async fn a_blob_that_doesnt_match_its_id_is_refused() {
        let blob_id = BlobId::new(b"other");
        let wrong_id = Blob { blob_id, bytes: b"abc".to_vec() };
        let message = format!("Blob {blob_id} doesn't match its contents");
        let refused = refusal(read_commit(vec![CommitFrame::Blob(wrong_id)], READ_LEN).await);
        assert_eq!(refused, (StatusCode::BAD_REQUEST, message));
    }

    /// The header of a final binary stream frame whose 64-bit length is `len`, followed by `bytes_after` bytes.
    fn header_claiming(len: u64, bytes_after: usize) -> Vec<u8> {
        let mut bytes = vec![0x82, 127];
        bytes.extend_from_slice(&len.to_be_bytes());
        bytes.resize(bytes.len() + bytes_after, 0);
        bytes
    }

    /// The request decoder used to buffer however many bytes a frame header claimed, so a client could make the
    /// server buffer until it ran out of memory, and adding the header's own length to one near `u64::MAX`
    /// overflowed. Now the frame is refused as soon as its header arrives, while the client is still sending.
    #[tokio::test]
    async fn a_frame_claiming_more_than_the_maximum_is_refused_as_soon_as_its_header_arrives() {
        for len in [MAX_REQUEST_FRAME_LEN as u64 + 1, 1 << 32, 1 << 63, u64::MAX - 9, u64::MAX] {
            let mut stream = upload(&header_claiming(len, 100), READ_LEN, false).await;
            let next = tokio::time::timeout(Duration::from_secs(1), stream.next()).await;
            assert_eq!(next.ok(), Some(Some(Err(StreamingError::Decoding))), "a frame claiming {len} bytes");
            assert!(stream.next().await.is_none(), "the stream didn't end after a frame claiming {len} bytes");
        }
    }

    #[tokio::test]
    async fn a_commit_with_a_frame_over_the_maximum_is_refused() {
        let mut stream = upload(&header_claiming(u64::MAX, 0), READ_LEN, false).await;
        let err = tokio::time::timeout(Duration::from_secs(1), read_meta(&mut stream)).await
            .expect("refused without waiting")
            .expect_err("refused");
        assert_eq!(err.to_string(), "Failed to read commit stream: The stream failed to decode a chunk");
    }

    #[tokio::test]
    async fn a_frame_of_the_maximum_waits_for_its_bytes_then_decodes() -> Result<(), anyhow::Error> {
        // The payload is a CBOR byte string (`0x5a` and a 4-byte length) that fills the frame exactly.
        let string_len = MAX_REQUEST_FRAME_LEN - 5;
        let mut body = header_claiming(MAX_REQUEST_FRAME_LEN.try_into()?, 0);
        body.push(0x5a);
        body.extend_from_slice(&u32::try_from(string_len)?.to_be_bytes());
        body.resize(body.len() + string_len, 0x5a);

        let mut waiting = upload(&body[..body.len() - 1], READ_LEN, false).await;
        assert!(tokio::time::timeout(Duration::from_millis(200), waiting.next()).await.is_err(), "didn't wait for the last byte");

        let mut stream = upload(&body, READ_LEN, true).await;
        let payload = stream.next().await.expect("a frame")?;
        assert_eq!(payload.len(), string_len);
        assert!(stream.next().await.is_none(), "more than one frame");
        Ok(())
    }
}
