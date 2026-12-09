use std::time::Duration;

use bytes::Bytes;
use common::db::{blob::Blob, branch::BranchId, diff::Rename, file::FileId, onetomany::branchparents::Parent};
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

/// The largest blob fits in a frame, so the request decoder's `MAX_REQUEST_FRAME_LEN` and `MAX_BLOB_LEN` agree.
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

fn path(path: &str) -> CommitFrame {
    CommitFrame::Path(FilePath { file_id: FileId::default(), path: path.to_owned(), ..FilePath::default() })
}

/// What `post_commit` reads from an upload of a meta frame with `renames`, and no other frames.
async fn read_commit_renaming(renames: Vec<Rename>) -> Result<CommitArgs, anyhow::Error> {
    let body = encode(vec![CommitFrame::Meta(CommitMeta { renames, ..meta() })]);
    let mut stream = upload(&body, READ_LEN, true).await;
    let meta = read_meta(&mut stream).await?;
    from_stream(&mut stream, meta).await
}

/// Paths every client would write outside its workspace folder, or into its `.pvcs` folder, on some system.
/// `FilePath::check_path`'s own tests cover the rest.
const OUT_OF_THE_WORKSPACE: [&str; 6] = ["../outside.txt", "/etc/passwd", ".pvcs/db/pvcs.db", ".PVCS/workspace.db", "a\\..\\..\\x", "C:/x"];

#[tokio::test]
async fn a_commit_with_a_path_out_of_the_workspace_is_refused() {
    for bad in OUT_OF_THE_WORKSPACE {
        let refused = refusal(read_commit(vec![path(""), path("a.txt"), path(bad)], READ_LEN).await);
        let reason = FilePath::check_path(bad).expect_err("a bad path").to_string();
        assert_eq!(refused, (StatusCode::BAD_REQUEST, reason), "{bad}");
    }
}

#[tokio::test]
async fn a_commit_renaming_from_or_to_a_path_out_of_the_workspace_is_refused() {
    for bad in OUT_OF_THE_WORKSPACE {
        let reason = FilePath::check_path(bad).expect_err("a bad path").to_string();
        for rename in [Rename { new_path: bad.to_owned(), old_path: "a.txt".to_owned() }, Rename { new_path: "a.txt".to_owned(), old_path: bad.to_owned() }] {
            let refused = refusal(read_commit_renaming(vec![rename.clone()]).await);
            assert_eq!(refused, (StatusCode::BAD_REQUEST, reason.clone()), "{rename:?}");
        }
    }
}

#[tokio::test]
async fn a_commit_with_good_paths_and_renames_is_read() -> Result<(), anyhow::Error> {
    let paths = ["", "a.txt", "dir", "dir/.pvcsignore", "dir/b c.txt"];
    let commit_args = read_commit(paths.into_iter().map(path).collect(), READ_LEN).await?;
    assert_eq!(commit_args.new_paths.iter().map(|path| path.path.as_str()).collect::<Vec<_>>(), paths);

    let rename = Rename { new_path: "dir/b c.txt".to_owned(), old_path: "a.txt".to_owned() };
    assert_eq!(read_commit_renaming(vec![rename.clone()]).await?.renames, [rename]);
    Ok(())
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
