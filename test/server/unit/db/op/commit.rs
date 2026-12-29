use std::time::Duration;

use bytes::Bytes;
use common::{db::{blob::Blob, branch::BranchId, diff::Rename, file::FileId, onetomany::branchparents::Parent, workspaceid::WorkspaceId}, paths::RepoPath, testing::rp};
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
        workspace_id: WorkspaceId::default(),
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
    path_of_names(rp(path))
}

fn path_of_names(path: RepoPath) -> CommitFrame {
    CommitFrame::File(CommittedFile { file_id: FileId::default(), path, ..CommittedFile::default() })
}

/// What `post_commit` reads from an upload of a meta frame with `renames`, and no other frames.
async fn read_commit_renaming(renames: Vec<Rename>) -> Result<CommitArgs, anyhow::Error> {
    let body = encode(vec![CommitFrame::Meta(CommitMeta { renames, ..meta() })]);
    let mut stream = upload(&body, READ_LEN, true).await;
    let meta = read_meta(&mut stream).await?;
    from_stream(&mut stream, meta).await
}

/// Paths every client would write outside its workspace folder, or into its `.pvcs` folder, on some system.
/// `paths::check_path`'s own tests cover the rest.
const OUT_OF_THE_WORKSPACE: [&str; 6] = ["../outside.txt", "/etc/passwd", ".pvcs/db/pvcs.db", ".PVCS/workspace.db", "a\\..\\..\\x", "C:/x"];

#[tokio::test]
async fn a_commit_with_a_path_out_of_the_workspace_is_refused() {
    for bad in OUT_OF_THE_WORKSPACE {
        let refused = refusal(read_commit(vec![path(""), path("a.txt"), path(bad)], READ_LEN).await);
        let reason = paths::check_path(&rp(bad)).expect_err("a bad path").to_string();
        assert_eq!(refused, (StatusCode::BAD_REQUEST, reason), "{bad}");
    }
}

/// A path's names are stored joined by `/`, so a name holding one would be read back as two, which could be `..`.
#[tokio::test]
async fn a_commit_with_a_name_holding_a_slash_is_refused() {
    for name in ["dir/b.txt", "../outside.txt", "a\\b"] {
        let bad = RepoPath::new(vec!["dir".to_owned(), name.to_owned()]);
        let refused = refusal(read_commit(vec![path(""), path("dir"), path_of_names(bad.clone())], READ_LEN).await);
        let reason = paths::check_path(&bad).expect_err("a bad path").to_string();
        assert_eq!(refused, (StatusCode::BAD_REQUEST, reason), "{name}");
    }
}

#[tokio::test]
async fn a_commit_renaming_from_or_to_a_path_out_of_the_workspace_is_refused() {
    for bad in OUT_OF_THE_WORKSPACE {
        let reason = paths::check_path(&rp(bad)).expect_err("a bad path").to_string();
        for rename in [Rename { new_path: rp(bad), old_path: rp("a.txt") }, Rename { new_path: rp("a.txt"), old_path: rp(bad) }] {
            let refused = refusal(read_commit_renaming(vec![rename.clone()]).await);
            assert_eq!(refused, (StatusCode::BAD_REQUEST, reason.clone()), "{rename:?}");
        }
    }
}

#[tokio::test]
async fn a_commit_with_good_paths_and_renames_is_read() -> Result<(), anyhow::Error> {
    let paths = ["", "a.txt", "dir", "dir/.pvcsignore", "dir/b c.txt"];
    let commit_args = read_commit(paths.into_iter().map(path).collect(), READ_LEN).await?;
    assert_eq!(commit_args.new_files.iter().map(|file| &file.path).collect::<Vec<_>>(), paths);

    let rename = Rename { new_path: rp("dir/b c.txt"), old_path: rp("a.txt") };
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

/// `create_commit` refuses a commit holding two names that some file system reads as one, as a workspace there could
/// only write one of them.
mod name_collisions {
    use common::{
        auth::user::User,
        db::{file::FileEntry, repository::{Repository, RepositoryId}},
        testing::{TestRepo, Tree},
    };
    use tokio::sync::broadcast::error::TryRecvError;

    use super::*;

    /// The rows a client sends for a commit from `parent` that adds an empty file at each of `added`, at the top beside
    /// the parent commit's unchanged entries.
    async fn adding(repo: &mut TestRepo, parent: CommitId, merge: Option<CommitId>, added: &[&str]) -> Result<CommitArgs, anyhow::Error> {
        let creation_time = jiff::Timestamp::now();
        let root_file_id = FileId::new(&creation_time);
        let ancestry = |parent_file_id, child_file_id| Ancestry { creation_time, parent_file_id, child_file_id, ..Ancestry::default() };
        let mut args = CommitArgs {
            message: "Adding".to_owned(),
            workspace_id: repo.workspace_id,
            parent: Parent::Commit(parent),
            merge,
            root_file_id,
            new_ancestries: vec![ancestry(FileId::ROOT_PARENT, root_file_id)],
            new_files: vec![CommittedFile { file_id: root_file_id, creation_time, path: RepoPath::root(), entry: toasty::Json(FileEntry::Directory), ..CommittedFile::default() }],
            ..CommitArgs::default()
        };
        let parent_root_file_id = repo.root_file_id(parent).await?;
        for unchanged in Ancestry::filter_by_parent_file_id(parent_root_file_id).exec(&mut repo.db).await? {
            args.new_ancestries.push(ancestry(root_file_id, unchanged.child_file_id));
        }
        for path in added {
            let file_id = FileId::new(&jiff::Timestamp::now());
            args.new_ancestries.push(ancestry(root_file_id, file_id));
            args.new_files.push(CommittedFile { file_id, creation_time, path: rp(path), entry: toasty::Json(FileEntry::File(vec![])), ..CommittedFile::default() });
        }
        Ok(args)
    }

    fn user(repo: &TestRepo) -> User {
        User { id: repo.user_id, ..User::default() }
    }

    async fn revision(repo: &mut TestRepo) -> Result<u64, anyhow::Error> {
        Ok(Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?.revision)
    }

    /// Checks `create_commit` refused `args` with `message` and wrote nothing: no commit, no rows for `args`' root, the
    /// repository's revision where it was, and no event published.
    async fn assert_refused(repo: &mut TestRepo, args: CommitArgs, message: &str) -> Result<(), anyhow::Error> {
        let revision_before = revision(repo).await?;
        let commits_before = Commit::all().exec(&mut repo.db).await?.len();
        let root_file_id = args.root_file_id;

        let user = user(repo);
        let events = Events::new();
        let mut listener = events.subscribe();
        let err = create_commit(&mut repo.db, &events, user, args).await.expect_err("refused");

        let err = err.downcast_ref::<HttpError>().unwrap_or_else(|| panic!("not an HttpError: {err:#}"));
        assert_eq!((err.status, err.message.clone().unwrap_or_default()), (StatusCode::BAD_REQUEST, message.to_owned()));
        assert_eq!(listener.try_recv().unwrap_err(), TryRecvError::Empty, "an event was published");
        assert_eq!(revision(repo).await?, revision_before, "the revision moved");
        assert_eq!(Commit::all().exec(&mut repo.db).await?.len(), commits_before, "a commit was written");
        assert!(Ancestry::filter_by_parent_file_id(root_file_id).exec(&mut repo.db).await?.is_empty(), "the new root's rows were written");
        assert!(CommittedFile::filter_by_file_id(root_file_id).first().exec(&mut repo.db).await?.is_none(), "the new root's file was written");
        Ok(())
    }

    /// The fixture's rows make a commit `create_commit` takes, so the refusals below are for the names alone.
    #[tokio::test]
    async fn a_commit_adding_another_name_is_created() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("Readme.md", "readme")).await?;
        let args = adding(&mut repo, c1, None, &["Other.md"]).await?;

        let user = user(&repo);
        let commit_id = create_commit(&mut repo.db, &Events::new(), user, args).await?;

        assert_eq!(repo.tree(commit_id).await?, Tree::new().file("Readme.md", "readme").file("Other.md", ""));
        Ok(())
    }

    #[tokio::test]
    async fn a_commit_adding_a_name_in_another_case_is_refused() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("Readme.md", "readme")).await?;
        let args = adding(&mut repo, c1, None, &["README.md"]).await?;

        assert_refused(&mut repo, args, r#""README.md" and "Readme.md" can't both be in a commit: some systems read them as one name"#).await
    }

    #[tokio::test]
    async fn a_commit_adding_two_names_differing_by_normalization_is_refused() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("a.txt", "a")).await?;
        let args = adding(&mut repo, c1, None, &["caf\u{E9}", "cafe\u{301}"]).await?;

        // The names are quoted as Rust's `Debug` does, which escapes a combining mark, so the two read differently
        assert_refused(&mut repo, args, "\"cafe\\u{301}\" and \"caf\u{E9}\" can't both be in a commit: some systems read them as one name").await
    }

    /// Each side of the merge added one of the names, so neither side's own commit held both.
    #[tokio::test]
    async fn a_merge_whose_sides_add_one_name_in_two_cases_is_refused() -> Result<(), anyhow::Error> {
        let mut repo = TestRepo::new().await?;
        let c1 = repo.commit(repo.main, &Tree::new().file("a.txt", "a")).await?;
        let feature = repo.branch("feature", Parent::Commit(c1)).await?;
        let c2 = repo.commit(feature, &Tree::new().file("a.txt", "a").file("foo.txt", "")).await?;
        let c3 = repo.commit(repo.main, &Tree::new().file("a.txt", "a").file("Foo.txt", "")).await?;
        let args = adding(&mut repo, c3, Some(c2), &["foo.txt"]).await?;

        assert_refused(&mut repo, args, r#""Foo.txt" and "foo.txt" can't both be in a commit: some systems read them as one name"#).await
    }
}
