//! `commit`, against a mock server: what it posts (the `CommitMeta` frame, then the commit's blobs, ancestries and
//! files), and the workspace afterwards.
//!
//! The mock answers as the server does. It reads the posted stream frame by frame, keeps what it got, and gives the
//! commit the next `CommitId`. It then answers the sync that follows with the rows the server would have written for
//! that commit (without the `CommitChange` rows and locks the server adds), so the workspace's repository ends up with
//! the commit, and `TestRepo::tree` can read it back: that checks the posted ancestries and files make one tree, each
//! file under the folder its path names.
//!
//! What's posted is checked against that tree and the parent commit's (`check_posted`): the files posted are exactly
//! those whose `FileId` differs from the parent's at their path (so everything unchanged keeps its `FileId`), each
//! posted ancestry is an edge of the new tree, every edge under a new folder is posted, and every blob a posted file
//! needs is posted or already on the server, with none posted that no file needs.
//!
//! A commit that fails, before posting anything or refused by the server, must leave the workspace as it was, its blob
//! cache included (`commit_fails`).
//!
//! Each test installs a `TestHome` and saves a session for the mock server.

use std::{
    collections::{BTreeMap, BTreeSet, HashMap, HashSet},
    path::PathBuf,
    sync::{Arc, Mutex},
};

use bytes::Bytes;
use common::{
    auth::{loginsession::LoginSession, validation::serverurl::ServerUrl},
    client::{commit::commit, merge::apply_merge, sessionstore::save_session},
    get_workspace, open_workspace_db,
    clientargs::{CommitFrame, CommitMeta, SyncResponse},
    db::{
        blob::{Blob, BlobId},
        branch::Branch,
        commit::{Commit, CommitId},
        committedfile::CommittedFile,
        diff::Rename,
        file::{FileEntry, FileId},
        manytomany::ancestry::Ancestry,
        onetomany::{branchcommits::BranchCommits, branchparents::Parent},
        repository::{Repository, RepositoryId},
        user::UserId,
    },
    paths::{blobs_dir, full_path},
    testing::{TestHome, TestWorkspace, Tree, rp},
    workspace::{
        manytomany::pendingfile::{PendingFile, PendingFileType},
        op::{
            deletefile::delete_file,
            pending::{refresh_pending, update_pending_file_to_be_committed},
            renamefile::rename_file,
            undo::undo,
        },
        workspace::WorkspaceId,
    },
};
use dioxus::fullstack::{CborEncoding, Encoding, decode_stream_frame};
use jiff::Timestamp;
use serde_json::json;
use wiremock::{
    Mock, MockServer, Request, Respond, ResponseTemplate,
    matchers::{body_json, header, method, path},
};

/// The access token of the session saved for the mock server, which every request must carry.
const TOKEN: &str = "access";

const MESSAGE: &str = "The commit's message";

/// A session far from expiry, so it's used as it is.
fn session() -> LoginSession {
    LoginSession {
        access_token: TOKEN.to_owned(),
        token_type: "bearer".to_owned(),
        expires_at: "2100-01-01T00:00:00Z".parse().unwrap(),
        refresh_token: "refresh".to_owned(),
        ..LoginSession::default()
    }
}

/// What a commit posted, frame by frame.
#[derive(Debug, Clone)]
struct Posted {
    meta: CommitMeta,
    blobs: Vec<Blob>,
    ancestries: Vec<Ancestry>,
    files: Vec<CommittedFile>,
    /// When the mock got it, which is after the commit read every file it commits.
    received_at: Timestamp,
}

/// Splits a posted body into its frames, each a `CommitFrame`'s CBOR wrapped as a CBOR byte string in a stream frame,
/// and reads them as the server does: a meta frame first, and only one.
fn decode_commit(body: &[u8]) -> Result<Posted, String> {
    let mut frames = vec![];
    let mut rest = body;
    while !rest.is_empty() {
        let (header_len, len) = match rest {
            [0x82, 127, len @ ..] if len.len() >= 8 => (10, u64::from_be_bytes(len[..8].try_into().unwrap()) as usize),
            [0x82, 126, len @ ..] if len.len() >= 2 => (4, u16::from_be_bytes(len[..2].try_into().unwrap()) as usize),
            [0x82, len, ..] if *len <= 125 => (2, *len as usize),
            _ => return Err(format!("A frame starts with {:?}", &rest[..rest.len().min(10)])),
        };
        let frame_len = header_len + len;
        if rest.len() < frame_len {
            return Err(format!("A frame of {len} bytes has {} after its header", rest.len() - header_len));
        }
        let raw = decode_stream_frame::<Bytes, CborEncoding>(Bytes::copy_from_slice(&rest[..frame_len]))
            .ok_or("A frame isn't a CBOR byte string")?;
        frames.push(CborEncoding::decode::<CommitFrame>(raw).ok_or("A frame isn't a CommitFrame")?);
        rest = &rest[frame_len..];
    }

    let mut frames = frames.into_iter();
    let Some(CommitFrame::Meta(meta)) = frames.next() else { return Err("The first frame isn't the meta frame".into()) };
    let mut posted = Posted { meta, blobs: vec![], ancestries: vec![], files: vec![], received_at: Timestamp::now() };
    for frame in frames {
        match frame {
            CommitFrame::Meta(_) => return Err("A second meta frame".into()),
            CommitFrame::Blob(blob) => posted.blobs.push(blob),
            CommitFrame::Ancestry(ancestry) => posted.ancestries.push(ancestry),
            CommitFrame::File(file) => posted.files.push(file),
        }
    }
    Ok(posted)
}

#[derive(Default)]
struct Received {
    posted: Option<Posted>,
    /// What the sync after the commit is answered with: the commit's rows.
    sync: Option<SyncResponse>,
}

/// Takes a posted commit as the server does, answering with its `CommitId` and keeping its rows for the next sync.
struct CommitResponder {
    repository: Repository,
    branch: Branch,
    /// Who the server takes the commit to be from: the signed in user.
    user_id: UserId,
    parent_commit_id: Option<CommitId>,
    received: Arc<Mutex<Received>>,
}

impl Respond for CommitResponder {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let posted = match decode_commit(&request.body) {
            Ok(posted) => posted,
            Err(err) => return ResponseTemplate::new(400).set_body_json(json!({ "message": err })),
        };
        let revision = self.repository.revision + 1;
        let commit_id = CommitId::new(self.repository.commit_count);
        let creation_time = Timestamp::now();
        let sync = SyncResponse {
            repository: Repository { revision, commit_count: self.repository.commit_count + 1, ..self.repository.clone() },
            full_resync: false,
            branches: vec![],
            commits: vec![Commit {
                commit_id,
                root_file_id: posted.meta.root_file_id,
                message: posted.meta.message.clone(),
                creation_time,
                user_id: self.user_id,
                parent_commit_id: self.parent_commit_id,
                merge_from_commit_id: posted.meta.merge,
                revision,
                branch_commit: Default::default(),
            }],
            branch_commits: vec![BranchCommits {
                branch_id: self.branch.branch_id,
                commit_id,
                creation_time,
                revision,
                branch: Default::default(),
                commit: Default::default(),
            }],
            branch_parents: vec![],
            committed_files: posted.files.iter().map(|file| CommittedFile { creation_time, revision, ..file.clone() }).collect(),
            ancestries: posted.ancestries.iter().map(|ancestry| Ancestry { creation_time, revision, ..ancestry.clone() }).collect(),
            commit_changes: vec![],
            locks: vec![],
            lock_rules: vec![],
            lock_rule_destinations: vec![],
            deleted_branches: vec![],
            deleted_commits: vec![],
            deleted_locks: vec![],
        };
        let mut received = self.received.lock().unwrap();
        received.posted = Some(posted);
        received.sync = Some(sync);
        ResponseTemplate::new(200).set_body_json(commit_id)
    }
}

/// Answers the sync after the commit with the commit's rows, or fails when nothing was committed.
struct SyncResponder(Arc<Mutex<Received>>);

impl Respond for SyncResponder {
    fn respond(&self, _: &Request) -> ResponseTemplate {
        match &self.0.lock().unwrap().sync {
            Some(sync) => ResponseTemplate::new(200).set_body_bytes(common::testing::sync::sync_frame(sync.clone())),
            None => ResponseTemplate::new(500),
        }
    }
}

/// A mock server for `ws`'s repository, which takes one commit.
struct CommitServer {
    server: MockServer,
    received: Arc<Mutex<Received>>,
    /// The blobs the server has before the commit: every one the workspace's repository was committed with.
    blobs: HashSet<BlobId>,
}

/// How the mock server takes the commit.
enum Answer {
    /// It takes it, and the sync after it gets its rows.
    Takes,
    /// It answers the commit with this, and expects no sync after it.
    Refuses(ResponseTemplate),
    /// It expects the commit to fail before anything is posted, so it's only asked for its revision.
    NothingPosted,
    /// It expects the commit to be refused before the server is asked anything.
    NothingAsked,
}

impl CommitServer {
    /// Starts the server, points `ws` at it, and saves a session for it. It expects the requests of one commit: the
    /// revision (the workspace's own, so nothing is synced first), a heartbeat, the commit, and the sync after it.
    async fn start(ws: &mut TestWorkspace) -> Result<Self, anyhow::Error> {
        Self::start_answering(ws, Answer::Takes).await
    }

    /// `start`, with the server taking the commit as `answer` says, and expecting only the requests that leads to.
    async fn start_answering(ws: &mut TestWorkspace, answer: Answer) -> Result<Self, anyhow::Error> {
        common::install_crypto_provider();
        let server = MockServer::start().await;
        let url = ServerUrl::try_new(server.address().to_string())?;
        ws.set_server_url(url.clone()).await?;
        save_session(&url, &session()).await?;

        let repository = Repository::get_by_repository_id(&mut ws.repo.db, RepositoryId::default()).await?;
        let working_parent = ws.workspace().await?.working_parent;
        let branch = Branch::get_from_parent(&mut ws.repo.db, &working_parent).await?.expect("The working parent has a branch");
        let parent_commit_id = ws.repo.parent_commit_id(&working_parent).await?;
        let received = Arc::new(Mutex::new(Received::default()));
        let bearer = || header("authorization", format!("Bearer {TOKEN}"));

        Mock::given(method("GET")).and(path("/api/v1/revision")).and(bearer())
            .respond_with(ResponseTemplate::new(200).set_body_json(repository.revision))
            .expect(u64::from(!matches!(answer, Answer::NothingAsked)))
            .mount(&server).await;
        let posts = u64::from(!matches!(answer, Answer::NothingPosted | Answer::NothingAsked));
        Mock::given(method("GET")).and(path("/api/v1/heartbeat"))
            .respond_with(ResponseTemplate::new(200))
            .expect(posts)
            .mount(&server).await;
        let commit = Mock::given(method("POST")).and(path("/api/v1/commit")).and(bearer())
            .and(header("content-type", CborEncoding::stream_content_type()));
        let syncs = u64::from(matches!(answer, Answer::Takes));
        match answer {
            Answer::Refuses(response) => commit.respond_with(response),
            Answer::Takes | Answer::NothingPosted | Answer::NothingAsked => commit.respond_with(CommitResponder { repository: repository.clone(), branch, user_id: ws.repo.user_id, parent_commit_id, received: received.clone() }),
        }
            .expect(posts)
            .mount(&server).await;
        Mock::given(method("POST")).and(path("/api/v1/sync")).and(bearer())
            .and(body_json(json!({ "since_revision": repository.revision })))
            .respond_with(SyncResponder(received.clone()))
            .expect(syncs)
            .mount(&server).await;

        Ok(Self { server, received, blobs: ws.repo.blobs().iter().map(|blob| blob.blob_id).collect() })
    }

    fn posted(&self) -> Posted {
        self.received.lock().unwrap().posted.clone().expect("Nothing was posted")
    }
}

/// What a successful commit did, once `check_posted` has checked it.
struct Committed {
    commit_id: CommitId,
    posted: Posted,
    /// The paths whose `FileId` differs from the parent commit's, `""` being the root: exactly the files posted.
    new_file_ids: Vec<String>,
}

/// The `FileId` at each path of `commit`, the root (`""`) included, or nothing for no commit.
async fn file_ids(ws: &mut TestWorkspace, commit: Option<CommitId>) -> Result<BTreeMap<String, FileId>, anyhow::Error> {
    let Some(commit) = commit else { return Ok(BTreeMap::new()) };
    let mut file_ids = ws.repo.file_ids(commit).await?;
    file_ids.insert(String::new(), ws.repo.root_file_id(commit).await?);
    Ok(file_ids)
}

/// The folder `path` is in, `""` for the root, or `None` for the root itself.
fn parent_path(path: &str) -> Option<&str> {
    match path {
        "" => None,
        _ => Some(path.rsplit_once('/').map_or("", |(parent, _)| parent)),
    }
}

/// Checks what `server` got against the commit `commit_id` made from `parent`, as the module docs describe.
async fn check_posted(ws: &mut TestWorkspace, server: &CommitServer, parent: Option<CommitId>, commit_id: CommitId) -> Result<Committed, anyhow::Error> {
    let posted = server.posted();
    let old = file_ids(ws, parent).await?;
    let new = file_ids(ws, Some(commit_id)).await?;
    assert_eq!(posted.meta.root_file_id, new[""], "The meta frame's root isn't the commit's");

    let new_file_ids = new.iter()
        .filter(|(path, file_id)| old.get(*path) != Some(file_id))
        .map(|(path, file_id)| (path.clone(), *file_id))
        .collect::<BTreeMap<_, _>>();
    let posted_files = posted.files.iter().map(|file| (file.path.to_slash(), file.file_id)).collect::<BTreeMap<_, _>>();
    assert_eq!(posted_files.len(), posted.files.len(), "A file was posted twice: {:?}", posted.files);
    assert_eq!(posted_files, new_file_ids, "The files posted aren't the ones with new FileIds");

    // The tree's edges, by child, and the ones that have to be posted: the root's, and those under a new folder
    let edges = new.iter()
        .map(|(path, file_id)| (*file_id, parent_path(path).map_or(FileId::default(), |parent| new[parent])))
        .collect::<HashMap<_, _>>();
    let expected_edges = new.iter()
        .filter(|(path, _)| parent_path(path).is_none_or(|parent| new_file_ids.contains_key(parent)))
        .map(|(_, file_id)| (edges[file_id], *file_id))
        .collect::<HashSet<_>>();
    let posted_edges = posted.ancestries.iter().map(|ancestry| (ancestry.parent_file_id, ancestry.child_file_id)).collect::<HashSet<_>>();
    assert_eq!(posted_edges.len(), posted.ancestries.len(), "An ancestry was posted twice");
    assert_eq!(posted_edges, expected_edges, "The ancestries posted aren't the new tree's edges under new folders");

    let posted_blobs = posted.blobs.iter().map(|blob| blob.blob_id).collect::<HashSet<_>>();
    assert_eq!(posted_blobs.len(), posted.blobs.len(), "A blob was posted twice");
    for blob in &posted.blobs {
        assert_eq!(BlobId::new(&blob.bytes), blob.blob_id, "A blob doesn't match its ID");
    }
    let needed = posted.files.iter()
        .filter_map(|file| match &file.entry.0 {
            FileEntry::File(blob_ids) => Some(blob_ids.iter().copied()),
            FileEntry::Directory => None,
        })
        .flatten()
        .collect::<HashSet<_>>();
    assert!(posted_blobs.is_subset(&needed), "A blob was posted that no posted file needs");
    let missing = needed.iter().filter(|blob_id| !posted_blobs.contains(blob_id) && !server.blobs.contains(blob_id)).count();
    assert_eq!(missing, 0, "Blobs posted files need are neither posted nor on the server");

    Ok(Committed { commit_id, posted, new_file_ids: new_file_ids.into_keys().collect() })
}

/// Commits what's pending in `ws` to a mock server, checks what was posted and the workspace afterwards, and gives what
/// it did. The commit's tree must be `expected`.
async fn commit_checked(ws: &mut TestWorkspace, expected: &Tree) -> Result<Committed, anyhow::Error> {
    let committed = commit_checked_but_disk(ws, expected).await?;
    ws.check_disk().await?;
    Ok(committed)
}

/// `commit_checked`, without checking that the pending changes describe what's on disk afterwards.
async fn commit_checked_but_disk(ws: &mut TestWorkspace, expected: &Tree) -> Result<Committed, anyhow::Error> {
    let server = CommitServer::start(ws).await?;
    let workspace = ws.workspace().await?;
    let parent = ws.working_commit().await?;
    let before = Timestamp::now();

    let commit_id = commit(MESSAGE, &ws.dir).await?;
    server.server.verify().await;

    assert_eq!(ws.repo.latest_commit(ws.repo.main).await?, Some(commit_id), "The commit isn't main's latest");
    assert_eq!(ws.repo.tree(commit_id).await?, *expected);
    let committed = check_posted(ws, &server, parent, commit_id).await?;
    let meta = &committed.posted.meta;
    assert_eq!((meta.message.as_str(), &meta.workspace_name, &meta.parent), (MESSAGE, &workspace.name, &workspace.working_parent));

    // The workspace works from the commit, and its files matched it from before any was read
    let after = ws.workspace().await?;
    assert_eq!(after.working_parent, Parent::Commit(commit_id));
    assert_eq!(after.active_merge.0, None);
    let received_at = committed.posted.received_at;
    assert!(before <= after.files_matched_at && after.files_matched_at <= received_at, "{before} <= {} <= {received_at}", after.files_matched_at);

    Ok(committed)
}

/// Commits what's pending in `ws`, which is everything on disk, so the commit has what's on disk and nothing's left
/// pending.
async fn commit_all(ws: &mut TestWorkspace) -> Result<Committed, anyhow::Error> {
    let disk = ws.disk_tree()?;
    let committed = commit_checked(ws, &disk).await?;
    assert_eq!(ws.pending().await?, Vec::<String>::new());
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, Vec::<String>::new(), "refresh_pending found something the commit left out");
    Ok(committed)
}

/// The renames sent, as `old -> new`, sorted.
fn renames(posted: &Posted) -> Vec<String> {
    let mut renames = posted.meta.renames.iter()
        .map(|Rename { new_path, old_path }| format!("{old_path} -> {new_path}"))
        .collect::<Vec<_>>();
    renames.sort();
    renames
}

/// Renames on disk, then tells `rename_file`, as the watcher does.
async fn renamed(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
    ws.rename(from, to)?;
    rename_file(&ws.dir, &rp(from), rp(to)).await
}

/// Deletes on disk, then tells `delete_file`, as the watcher does.
async fn removed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    ws.remove(path)?;
    delete_file(&ws.dir, &ws.path(path)).await
}

/// Bytes enough to be split into several blobs, which differ from each other.
fn several_blobs() -> Vec<u8> {
    (0..5000u32).map(|i| (i * 7 % 251) as u8).collect()
}

/// Files and folders at three depths, with a file of several blobs.
fn tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("b/c.txt", "c")
        .file("b/d/e.txt", "e")
        .file("f.txt", "f")
        .file("big.bin", several_blobs())
        .dir("empty")
}

#[tokio::test]
async fn the_first_commit_on_a_branch_sends_everything() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut ws = TestWorkspace::new().await?;
    for (path, contents) in [("a.txt", "a".as_bytes()), ("b/c.txt", b"c"), ("big.bin", &several_blobs())] {
        ws.write(path, contents)?;
    }
    ws.mkdir("empty")?;
    refresh_pending(&ws.dir).await?;

    let committed = commit_all(&mut ws).await?;
    assert_eq!(committed.posted.meta.parent, Parent::Branch(ws.repo.main));
    assert_eq!(committed.posted.meta.merge, None);
    assert_eq!(committed.new_file_ids, ["", "a.txt", "b", "b/c.txt", "big.bin", "empty"]);
    assert!(committed.posted.blobs.len() > 3, "big.bin wasn't sent as several blobs");
    Ok(())
}

/// The IDs of the blobs `contents` is split into, each a blob of its own when it's small.
fn blob_id(contents: &str) -> BlobId {
    BlobId::new(contents.as_bytes())
}

fn posted_blobs(committed: &Committed) -> HashSet<BlobId> {
    committed.posted.blobs.iter().map(|blob| blob.blob_id).collect()
}

async fn not_to_be_committed(ws: &TestWorkspace, path: &str) -> Result<(), anyhow::Error> {
    update_pending_file_to_be_committed(&ws.dir, false, rp(path)).await
}

mod changes {
    use super::*;

    #[tokio::test]
    async fn adds_changes_and_deletes_send_only_what_they_touch() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("n.txt", "n")?;
        ws.write("b/c.txt", "c2")?;
        ws.remove("f.txt")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["b/c.txt: Changed", "f.txt: Delete", "n.txt: Add"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "b", "b/c.txt", "n.txt"]);
        assert_eq!(posted_blobs(&committed), HashSet::from([blob_id("c2"), blob_id("n")]));
        assert_eq!(committed.posted.meta.merge, None);
        assert_eq!(renames(&committed.posted), Vec::<String>::new());
        Ok(())
    }

    #[tokio::test]
    async fn a_file_deep_down_changed_gives_new_ids_only_to_the_folders_it_is_in() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("b/d/e.txt", "e2")?;
        refresh_pending(&ws.dir).await?;

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "b", "b/d", "b/d/e.txt"]);
        assert_eq!(posted_blobs(&committed), HashSet::from([blob_id("e2")]));
        Ok(())
    }

    #[tokio::test]
    async fn a_file_deleted_from_a_folder_leaves_the_folder() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("b/d/e.txt")?;
        refresh_pending(&ws.dir).await?;

        let committed = commit_all(&mut ws).await?;
        assert!(ws.disk_tree()?.get("b/d").is_some());
        assert_eq!(committed.new_file_ids, ["", "b", "b/d"]);
        assert_eq!(posted_blobs(&committed), HashSet::new());
        Ok(())
    }

    #[tokio::test]
    async fn an_empty_folder_and_an_empty_file_are_added() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.mkdir("b/new")?;
        ws.write("b/empty.txt", "")?;
        refresh_pending(&ws.dir).await?;

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "b", "b/empty.txt", "b/new"]);
        assert_eq!(posted_blobs(&committed), HashSet::new());
        Ok(())
    }

    /// Every blob of a changed file is sent, those the server already has included: a file of several blobs changed
    /// in one place sends them all.
    #[tokio::test]
    async fn a_file_of_several_blobs_changed_in_one_place_sends_all_its_blobs() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        let mut big = several_blobs();
        big[4000] ^= 1;
        ws.write("big.bin", &big)?;
        refresh_pending(&ws.dir).await?;

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "big.bin"]);
        let FileEntry::File(blob_ids) = &committed.posted.files.iter().find(|file| file.path == rp("big.bin")).unwrap().entry.0 else {
            panic!("big.bin was sent as a folder");
        };
        assert_eq!(posted_blobs(&committed), blob_ids.iter().copied().collect());
        assert!(blob_ids.iter().any(|blob_id| ws_had(&ws, blob_id)), "No blob of big.bin was unchanged");
        Ok(())
    }

    fn ws_had(ws: &TestWorkspace, blob_id: &BlobId) -> bool {
        ws.repo.blobs().iter().any(|blob| blob.blob_id == *blob_id)
    }
}

mod renames {
    use super::*;

    #[tokio::test]
    async fn a_renamed_file_is_sent_at_its_new_path_with_its_rename() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a.txt", "z.txt").await?;
        assert_eq!(ws.pending().await?, ["z.txt: Renamed from a.txt"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "z.txt"]);
        assert_eq!(renames(&committed.posted), ["a.txt -> z.txt"]);
        assert_eq!(posted_blobs(&committed), HashSet::from([blob_id("a")]));
        Ok(())
    }

    /// A pending rename only keeps the name renamed from, so a move to another folder is a delete and an add, and the
    /// commit sends no rename for it.
    #[tokio::test]
    async fn a_file_moved_to_another_folder_is_sent_as_a_delete_and_an_add() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "b/c.txt", "empty/c.txt").await?;
        assert_eq!(ws.pending().await?, ["b/c.txt: Delete", "empty/c.txt: Add"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "b", "empty", "empty/c.txt"]);
        assert_eq!(renames(&committed.posted), Vec::<String>::new());
        assert_eq!(posted_blobs(&committed), HashSet::from([blob_id("c")]));
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_and_changed_file_sends_its_new_contents_with_its_rename() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "f.txt", "g.txt").await?;
        ws.write("g.txt", "g")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["g.txt: RenamedAndChanged from f.txt"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "g.txt"]);
        assert_eq!(renames(&committed.posted), ["f.txt -> g.txt"]);
        assert_eq!(posted_blobs(&committed), HashSet::from([blob_id("g")]));
        Ok(())
    }

    /// A renamed folder's contents are copied to the new path, each with a new `FileId` (a `CommittedFile` has the one
    /// path), and their blobs, which the server has, aren't sent.
    #[tokio::test]
    async fn a_renamed_folder_brings_what_it_holds() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "b", "q").await?;
        assert_eq!(ws.pending().await?, ["q/: Renamed from b/"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "q", "q/c.txt", "q/d", "q/d/e.txt"]);
        assert_eq!(renames(&committed.posted), ["b -> q"]);
        assert_eq!(posted_blobs(&committed), HashSet::new());
        Ok(())
    }

    #[tokio::test]
    async fn a_renamed_folder_with_changes_inside_sends_them() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "b", "q").await?;
        ws.write("q/c.txt", "c2")?;
        ws.write("q/d/n.txt", "n")?;
        ws.remove("q/d/e.txt")?;
        refresh_pending(&ws.dir).await?;

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "q", "q/c.txt", "q/d", "q/d/n.txt"]);
        assert_eq!(renames(&committed.posted), ["b -> q"]);
        assert_eq!(posted_blobs(&committed), HashSet::from([blob_id("c2"), blob_id("n")]));
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_moved_out_of_its_folder_is_sent_as_a_delete_and_an_add() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "b/d", "d2").await?;
        assert_eq!(ws.pending().await?, ["b/d/: Delete", "b/d/e.txt: Delete", "d2/: Add", "d2/e.txt: Add"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "b", "d2", "d2/e.txt"]);
        assert_eq!(renames(&committed.posted), Vec::<String>::new());
        Ok(())
    }

    /// The renames sent give where each renamed item was in the parent commit, following the folder it's in.
    #[tokio::test]
    async fn a_file_renamed_inside_a_renamed_folder_is_sent_from_where_it_was() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "b", "q").await?;
        renamed(&ws, "q/c.txt", "q/c2.txt").await?;

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "q", "q/c2.txt", "q/d", "q/d/e.txt"]);
        assert_eq!(renames(&committed.posted), ["b -> q", "b/c.txt -> q/c2.txt"]);
        Ok(())
    }

    /// A rename over something is a delete and an add, so two files swapped through a third name are two changes.
    #[tokio::test]
    async fn two_files_swapped_are_sent_as_two_changes() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        renamed(&ws, "a.txt", "tmp.txt").await?;
        renamed(&ws, "f.txt", "a.txt").await?;
        renamed(&ws, "tmp.txt", "f.txt").await?;
        assert_eq!(ws.pending().await?, ["a.txt: Changed", "f.txt: Changed"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(ws.repo.tree(committed.commit_id).await?.get("a.txt"), tree().get("f.txt"));
        assert_eq!(committed.new_file_ids, ["", "a.txt", "f.txt"]);
        assert_eq!(renames(&committed.posted), Vec::<String>::new());
        Ok(())
    }
}

/// A renamed folder committed without some of what's pending under it. The commit copies the folder's contents to
/// its new path with new `FileId`s, so the changes left pending have to name those copies, as they're what the
/// workspace now works from. They named the folder's old contents, so `refresh_pending` took a renamed file for a new
/// one and its old path for deleted, and a renamed folder for deleted and added again with what it holds changed.
mod renamed_folders_committed_in_part {
    use super::*;

    /// What's left out of the first commit, inside the folder `b` renamed to `q`.
    #[derive(Debug, Clone, Copy)]
    enum Left {
        /// A folder in it renamed before it was: its old path is then in a folder the first commit made, where the
        /// second commit has to find what it holds.
        RenamedFolder,
        RenamedFile,
        ChangedFile,
        DeletedFile,
    }

    /// Renames `b` to `q`, makes the change `left` inside it and marks only that not to be committed. Gives what's left
    /// pending after the first commit, and the second commit's tree.
    async fn start(ws: &TestWorkspace, left: Left) -> Result<(&'static str, Tree), anyhow::Error> {
        let moved = tree().without("b").file("q/c.txt", "c").file("q/d/e.txt", "e");
        Ok(match left {
            Left::RenamedFolder => {
                renamed(ws, "b/d", "b/d2").await?;
                renamed(ws, "b", "q").await?;
                assert_eq!(ws.pending().await?, ["q/: Renamed from b/", "q/d2/: Renamed from b/d/"]);
                not_to_be_committed(ws, "q/d2").await?;
                ("q/d2/: Renamed from q/d/ (not to be committed)", moved.without("q/d").file("q/d2/e.txt", "e"))
            },
            Left::RenamedFile => {
                renamed(ws, "b", "q").await?;
                renamed(ws, "q/c.txt", "q/c2.txt").await?;
                assert_eq!(ws.pending().await?, ["q/: Renamed from b/", "q/c2.txt: Renamed from b/c.txt"]);
                not_to_be_committed(ws, "q/c2.txt").await?;
                ("q/c2.txt: Renamed from q/c.txt (not to be committed)", moved.without("q/c.txt").file("q/c2.txt", "c"))
            },
            Left::ChangedFile => {
                renamed(ws, "b", "q").await?;
                ws.write("q/c.txt", "c2")?;
                refresh_pending(&ws.dir).await?;
                assert_eq!(ws.pending().await?, ["q/: Renamed from b/", "q/c.txt: Changed"]);
                not_to_be_committed(ws, "q/c.txt").await?;
                ("q/c.txt: Changed (not to be committed)", moved.file("q/c.txt", "c2"))
            },
            Left::DeletedFile => {
                renamed(ws, "b", "q").await?;
                removed(ws, "q/c.txt").await?;
                assert_eq!(ws.pending().await?, ["q/: Renamed from b/", "q/c.txt: Delete"]);
                not_to_be_committed(ws, "q/c.txt").await?;
                ("q/c.txt: Delete (not to be committed)", moved.without("q/c.txt"))
            },
        })
    }

    /// The first commit takes the folder's rename and leaves the change inside it pending, naming what it changes in
    /// the folder's copy at its new path.
    async fn commit_the_folder(ws: &mut TestWorkspace, left: Left) -> Result<Tree, anyhow::Error> {
        let (pending, second) = start(ws, left).await?;
        let first = tree().without("b").file("q/c.txt", "c").file("q/d/e.txt", "e");
        let committed = commit_checked(ws, &first).await?;
        assert_eq!(committed.new_file_ids, ["", "q", "q/c.txt", "q/d", "q/d/e.txt"]);
        assert_eq!(renames(&committed.posted), ["b -> q"]);
        assert_eq!(ws.pending().await?, [pending]);

        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, [pending], "refresh_pending read what was left pending otherwise");
        Ok(second)
    }

    #[rstest::rstest]
    #[case::a_renamed_folder(Left::RenamedFolder, &["", "q", "q/d2", "q/d2/e.txt"], &["q/d -> q/d2"])]
    #[case::a_renamed_file(Left::RenamedFile, &["", "q", "q/c2.txt"], &["q/c.txt -> q/c2.txt"])]
    #[case::a_changed_file(Left::ChangedFile, &["", "q", "q/c.txt"], &[])]
    #[case::a_deleted_file(Left::DeletedFile, &["", "q"], &[])]
    #[tokio::test]
    async fn leaves_what_is_under_it_to_commit_after_it(#[case] left: Left, #[case] new_file_ids: &[&str], #[case] expected_renames: &[&str]) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        let second = commit_the_folder(&mut ws, left).await?;

        update_pending_file_to_be_committed(&ws.dir, true, ws.pending_files().await?[0].path.clone()).await?;
        let committed = commit_all(&mut ws).await?;
        assert_eq!(ws.disk_tree()?, second);
        assert_eq!(committed.new_file_ids, new_file_ids);
        assert_eq!(renames(&committed.posted), expected_renames);
        Ok(())
    }

    #[rstest::rstest]
    #[tokio::test]
    async fn leaves_what_is_under_it_to_undo_after_it(#[values(Left::RenamedFolder, Left::RenamedFile, Left::ChangedFile, Left::DeletedFile)] left: Left) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        commit_the_folder(&mut ws, left).await?;

        update_pending_file_to_be_committed(&ws.dir, true, ws.pending_files().await?[0].path.clone()).await?;
        undo(ws.dir.clone()).await?;
        assert_eq!(ws.disk_tree()?, tree().without("b").file("q/c.txt", "c").file("q/d/e.txt", "e"));
        assert_eq!(ws.pending().await?, Vec::<String>::new());
        ws.check_disk().await?;
        Ok(())
    }
}

/// A commit of only the pending changes marked to be committed.
mod partial {
    use super::*;

    #[tokio::test]
    async fn a_change_not_to_be_committed_is_left_out_and_stays_pending() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.write("a.txt", "a2")?;
        ws.write("f.txt", "f2")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, "f.txt").await?;

        let committed = commit_checked(&mut ws, &tree().file("a.txt", "a2")).await?;
        assert_eq!(committed.new_file_ids, ["", "a.txt"]);
        assert_eq!(posted_blobs(&committed), HashSet::from([blob_id("a2")]));
        assert_eq!(ws.pending().await?, ["f.txt: Changed (not to be committed)"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_delete_and_a_rename_not_to_be_committed_stay_pending() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        ws.remove("f.txt")?;
        refresh_pending(&ws.dir).await?;
        renamed(&ws, "b", "q").await?;
        ws.write("n.txt", "n")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, "f.txt").await?;
        not_to_be_committed(&ws, "q").await?;

        let committed = commit_checked(&mut ws, &tree().file("n.txt", "n")).await?;
        assert_eq!(committed.new_file_ids, ["", "n.txt"]);
        assert_eq!(renames(&committed.posted), Vec::<String>::new());
        assert_eq!(ws.pending().await?, ["f.txt: Delete (not to be committed)", "q/: Renamed from b/ (not to be committed)"]);
        Ok(())
    }

    /// An editor that saves by renaming the file to a backup and writing it again leaves the file changed and the
    /// backup added, so committing only one of them is an ordinary partial commit, and the other one commits after it.
    #[rstest::rstest]
    #[case::the_backup_first("g.txt", tree().file("g.txt", "g").file("g.txt.bak", "g"))]
    #[case::the_new_file_first("g.txt.bak", tree().file("g.txt", "new"))]
    #[tokio::test]
    async fn a_file_saved_by_renaming_it_to_a_backup_commits_in_two_parts(#[case] left: &str, #[case] first: Tree) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree().file("g.txt", "g")).await?;
        renamed(&ws, "g.txt", "g.txt.bak").await?;
        ws.write("g.txt", "new")?;
        refresh_pending(&ws.dir).await?;
        assert_eq!(ws.pending().await?, ["g.txt: Changed", "g.txt.bak: Add"]);
        not_to_be_committed(&ws, left).await?;

        commit_checked(&mut ws, &first).await?;
        assert_eq!(ws.pending().await?.len(), 1);
        update_pending_file_to_be_committed(&ws.dir, true, rp(left)).await?;
        commit_all(&mut ws).await?;
        assert_eq!(ws.disk_tree()?, tree().file("g.txt", "new").file("g.txt.bak", "g"));
        Ok(())
    }
}

/// A folder deleted with what it holds, as `delete_file` records it: a delete for the folder and for each thing in it.
mod folder_deletes {
    use super::*;

    #[rstest::rstest]
    #[case::at_the_root("b", &[""])]
    #[case::in_a_folder("b/d", &["", "b"])]
    #[case::empty("empty", &[""])]
    #[tokio::test]
    async fn a_deleted_folder_is_committed_without_it(#[case] folder: &str, #[case] new_file_ids: &[&str]) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, folder).await?;
        assert!(ws.pending().await?.contains(&format!("{folder}/: Delete")));

        let committed = commit_checked(&mut ws, &tree().without(folder)).await?;
        assert_eq!(committed.new_file_ids, new_file_ids);
        assert_eq!(posted_blobs(&committed), HashSet::new());
        assert_eq!(ws.pending().await?, Vec::<String>::new());
        Ok(())
    }

    #[tokio::test]
    async fn a_folder_with_everything_in_it_deleted() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        removed(&ws, "b").await?;
        assert_eq!(ws.pending().await?, ["b/: Delete", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete"]);

        commit_checked(&mut ws, &tree().without("b")).await?;
        Ok(())
    }
}

mod merges {
    use super::*;

    /// The workspace's commit: the base tree and a file only it added.
    fn workspace_tree() -> Tree {
        tree().file("w.txt", "w")
    }

    #[tokio::test]
    async fn a_merge_commit_names_the_commit_merged_and_sends_the_merge() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let incoming = tree().file("n.txt", "n").file("b/c.txt", "c3");
        let (mut ws, from) = TestWorkspace::merging(&tree(), &workspace_tree(), &incoming).await?;
        apply_merge(&ws.dir).await?;

        let committed = commit_all(&mut ws).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().file("n.txt", "n").file("b/c.txt", "c3"));
        assert_eq!(committed.posted.meta.merge, Some(from));
        assert_eq!(committed.new_file_ids, ["", "b", "b/c.txt", "n.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn a_merge_with_changes_made_since_sends_both() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, from) = TestWorkspace::merging(&tree(), &workspace_tree(), &tree().file("n.txt", "n")).await?;
        apply_merge(&ws.dir).await?;
        ws.write("a.txt", "a2")?;
        refresh_pending(&ws.dir).await?;

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.posted.meta.merge, Some(from));
        assert_eq!(committed.new_file_ids, ["", "a.txt", "n.txt"]);
        Ok(())
    }

    /// A merge deleting a folder records a delete for it and for everything in it, as `delete_file` does.
    #[tokio::test]
    async fn a_merge_deleting_a_folder_is_committed_without_it() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, from) = TestWorkspace::merging(&tree(), &workspace_tree(), &tree().without("b")).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!(ws.merged().await?, ["b/: Delete", "b/c.txt: Delete", "b/d/: Delete", "b/d/e.txt: Delete"]);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(ws.disk_tree()?, workspace_tree().without("b"));
        assert_eq!(committed.posted.meta.merge, Some(from));
        assert_eq!(committed.new_file_ids, [""]);
        Ok(())
    }
}

/// The files in `ws`'s blob cache, by their path in it as read back from it: only for comparing the cache with itself
/// at another time. A path's folders are parts of a base64 blob ID, so on a case-insensitive file system (Windows,
/// macOS) two IDs can share a folder spelled as only one of them spells it, and a blob's own path may not be listed.
fn blob_files(ws: &TestWorkspace) -> Result<BTreeSet<PathBuf>, anyhow::Error> {
    let root = blobs_dir(&ws.dir);
    let mut files = BTreeSet::new();
    let mut folders = vec![root.clone()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            match path.is_dir() {
                true => folders.push(path),
                false => _ = files.insert(path.strip_prefix(&root)?.to_path_buf()),
            }
        }
    }
    Ok(files)
}

/// Commits what's pending in `ws` to a mock server that takes the commit as `answer` says, checks that the commit failed
/// and left the workspace as it was (its working parent, pending changes and blob cache), and gives its error.
async fn commit_fails(ws: &mut TestWorkspace, answer: Answer) -> Result<anyhow::Error, anyhow::Error> {
    let server = CommitServer::start_answering(ws, answer).await?;
    let workspace = ws.workspace().await?;
    let pending = ws.pending().await?;
    let blobs = blob_files(ws)?;
    let latest = ws.repo.latest_commit(ws.repo.main).await?;

    let err = commit(MESSAGE, &ws.dir).await.expect_err("The commit was made");
    server.server.verify().await;

    let after = ws.workspace().await?;
    assert_eq!(
        (after.working_parent, after.active_merge.0, after.files_matched_at),
        (workspace.working_parent, workspace.active_merge.0, workspace.files_matched_at),
    );
    assert_eq!(ws.pending().await?, pending);
    assert_eq!(blob_files(ws)?, blobs, "The blobs the commit wrote to the cache weren't taken out again");
    assert_eq!(ws.repo.latest_commit(ws.repo.main).await?, latest);
    Ok(err)
}

/// A commit that fails leaves the workspace as it was, taking out of the blob cache the blobs it wrote there, and the
/// changes can be committed afterwards.
mod failures {
    use super::*;

    /// Records a change to `a.txt` while nothing else is pending, so the commit reads it before what the tests make
    /// fail.
    async fn change_a(ws: &TestWorkspace) -> Result<(), anyhow::Error> {
        ws.write("a.txt", "a2")?;
        refresh_pending(&ws.dir).await
    }

    /// Changes `a.txt` again once `refresh_pending` has seen the first change, so the commit chunks contents the blob
    /// cache doesn't have and writes their blobs, which a failure has to take out again. Checks the commit reads `a.txt`
    /// first.
    async fn change_a_again(ws: &TestWorkspace) -> Result<(), anyhow::Error> {
        ws.write("a.txt", "a, changed again")?;
        // Looked up at its path rather than among `blob_files`, whose paths may be spelled otherwise (see there).
        assert!(!blobs_dir(&ws.dir).join(blob_id("a, changed again").path()).try_exists()?, "The blob cache already has a.txt's contents");
        let mut workspace_db = open_workspace_db(&ws.dir).await?;
        let pending_files = get_workspace(&mut workspace_db).await?.pending_files().exec(&mut workspace_db).await?;
        assert_eq!(pending_files.first().map(|pending_file| pending_file.path.to_slash()).as_deref(), Some("a.txt"), "The commit doesn't read a.txt first");
        Ok(())
    }

    /// The error's own message, and the kind of the I/O error under it.
    fn read_error(err: &anyhow::Error) -> (String, Option<std::io::ErrorKind>) {
        (err.to_string(), err.root_cause().downcast_ref::<std::io::Error>().map(std::io::Error::kind))
    }

    /// Something pending that's gone from disk by the time it's committed, with nothing having told the workspace.
    #[rstest::rstest]
    #[case::a_changed_file("b/c.txt", "b/c.txt: Changed")]
    #[case::an_added_file("n.txt", "n.txt: Add")]
    #[case::an_added_folder("n", "n/: Add")]
    #[tokio::test]
    async fn something_pending_gone_from_disk_fails_the_commit(#[case] gone: &str, #[case] pending: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        change_a(&ws).await?;
        match gone {
            "n" => ws.mkdir(gone)?,
            _ => ws.write(gone, "new")?,
        }
        refresh_pending(&ws.dir).await?;
        change_a_again(&ws).await?;
        assert_eq!(ws.pending().await?, ["a.txt: Changed", pending]);
        ws.remove(gone)?;

        let err = commit_fails(&mut ws, Answer::NothingPosted).await?;
        let full_path = full_path(&ws.dir, &rp(gone));
        assert_eq!(read_error(&err), (format!("Couldn't read {}", full_path.display()), Some(std::io::ErrorKind::NotFound)));

        refresh_pending(&ws.dir).await?;
        commit_all(&mut ws).await?;
        Ok(())
    }

    #[cfg(unix)]
    #[tokio::test]
    async fn a_pending_file_that_cannot_be_read_fails_the_commit() -> Result<(), anyhow::Error> {
        use std::os::unix::fs::PermissionsExt;

        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        change_a(&ws).await?;
        ws.write("b/c.txt", "c2")?;
        refresh_pending(&ws.dir).await?;
        change_a_again(&ws).await?;
        let path = ws.path("b/c.txt");
        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o000))?;
        if std::fs::File::open(&path).is_ok() {
            // Running as root, which reads it anyway
            return Ok(());
        }

        let err = commit_fails(&mut ws, Answer::NothingPosted).await?;
        let full_path = full_path(&ws.dir, &rp("b/c.txt"));
        assert_eq!(read_error(&err), (format!("Couldn't read {}", full_path.display()), Some(std::io::ErrorKind::PermissionDenied)));

        std::fs::set_permissions(&path, std::fs::Permissions::from_mode(0o644))?;
        commit_all(&mut ws).await?;
        Ok(())
    }

    #[tokio::test]
    async fn a_commit_the_server_refuses_gives_its_reason() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        change_a(&ws).await?;
        change_a_again(&ws).await?;
        let reason = "a.txt is locked by someone else";
        let refusal = ResponseTemplate::new(409).set_body_json(json!({ "message": reason, "code": 409 }));

        let err = commit_fails(&mut ws, Answer::Refuses(refusal)).await?;
        assert_eq!(err.to_string(), reason);

        let committed = commit_all(&mut ws).await?;
        assert_eq!(committed.new_file_ids, ["", "a.txt"]);
        Ok(())
    }

    #[tokio::test]
    async fn nothing_marked_to_be_committed_is_refused() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = TestWorkspace::with_tree(&tree()).await?;
        change_a(&ws).await?;
        ws.write("n.txt", "n")?;
        refresh_pending(&ws.dir).await?;
        not_to_be_committed(&ws, "a.txt").await?;
        not_to_be_committed(&ws, "n.txt").await?;

        let err = commit_fails(&mut ws, Answer::NothingAsked).await?;
        assert_eq!(err.to_string(), "None of the pending changes are marked to be committed");
        Ok(())
    }

    #[tokio::test]
    async fn a_merge_with_conflicts_left_to_resolve_is_refused() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _) = TestWorkspace::merging(&tree(), &tree().file("a.txt", "workspace"), &tree().file("a.txt", "incoming")).await?;

        let err = commit_fails(&mut ws, Answer::NothingAsked).await?;
        assert_eq!(err.to_string(), "The merge must be resolved before it can be committed");
        Ok(())
    }

    /// A merge commit has the whole merge, so a change made since applying it can't be left out.
    #[tokio::test]
    async fn a_merge_with_a_change_not_to_be_committed_is_refused() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (mut ws, _) = TestWorkspace::merging(&tree(), &tree(), &tree().file("n.txt", "n")).await?;
        apply_merge(&ws.dir).await?;
        change_a(&ws).await?;
        not_to_be_committed(&ws, "a.txt").await?;

        let err = commit_fails(&mut ws, Answer::NothingAsked).await?;
        assert_eq!(err.to_string(), "A merge can only be committed when all pending changes are marked to be committed");
        Ok(())
    }
}

/// A commit with nothing pending would change nothing, so it's refused, unless it's a merge's.
mod nothing_pending {
    use super::*;

    /// Refused before the server is asked anything, whether the branch has commits or not. It used to make a commit
    /// with no changes: the parent's tree under a new root.
    #[rstest::rstest]
    #[case::after_a_commit(true)]
    #[case::on_a_branch_with_no_commits(false)]
    #[tokio::test]
    async fn is_refused(#[case] committed: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut ws = match committed {
            true => TestWorkspace::with_tree(&tree()).await?,
            false => TestWorkspace::new().await?,
        };

        let err = commit_fails(&mut ws, Answer::NothingAsked).await?;
        assert_eq!(err.to_string(), "Nothing to commit");
        Ok(())
    }

    /// A merge of a commit bringing nothing new still has to be committed, to record it was merged.
    #[tokio::test]
    async fn but_a_merge_bringing_nothing_is_committed_as_a_merge() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let workspace = tree().file("w.txt", "w");
        let (mut ws, from) = TestWorkspace::merging(&tree(), &workspace, &tree()).await?;
        apply_merge(&ws.dir).await?;
        assert_eq!((ws.merged().await?, ws.pending().await?), (vec![], vec![]));

        let committed = commit_all(&mut ws).await?;
        assert_eq!(ws.repo.tree(committed.commit_id).await?, workspace);
        assert_eq!(committed.posted.meta.merge, Some(from));
        assert_eq!(committed.new_file_ids, [""]);
        Ok(())
    }
}

/// A rename only by case where the file system ignores case, as it usually does on Windows and macOS. Each test returns
/// early elsewhere unless the temporary folder ignores case (see `TestWorkspace::with_tree_ignoring_case`). The
/// commit has the new name and not the old one, which some systems would read as the same name.
mod case_only_renames {
    use super::*;

    /// Renames on disk only by case, through another name, as Linux's case-folding folders take a rename to the same
    /// name in another case as a rename to itself.
    fn rename_case(ws: &TestWorkspace, from: &str, to: &str) -> Result<(), anyhow::Error> {
        let other = format!("{from}.other");
        ws.rename(from, &other)?;
        ws.rename(&other, to)
    }

    /// Found by `refresh_pending`, a rename only by case is a delete and an add; told to `rename_file`, it's a rename.
    #[rustfmt::skip]
    #[rstest::rstest]
    #[case::of_a_file_found_by_refresh_pending("a.txt", "A.txt", false, &["", "A.txt"], &[])]
    #[case::of_a_folder_found_by_refresh_pending("b", "B", false, &["", "B", "B/c.txt", "B/d", "B/d/e.txt"], &[])]
    #[case::of_a_file_told_to_rename_file("a.txt", "A.txt", true, &["", "A.txt"], &["a.txt -> A.txt"])]
    #[case::of_a_folder_told_to_rename_file("b", "B", true, &["", "B", "B/c.txt", "B/d", "B/d/e.txt"], &["b -> B"])]
    #[tokio::test]
    async fn commits_the_new_name_only(#[case] from: &str, #[case] to: &str, #[case] told: bool, #[case] new_file_ids: &[&str], #[case] expected_renames: &[&str]) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let Some(mut ws) = TestWorkspace::with_tree_ignoring_case(&tree()).await? else { return Ok(()); };
        rename_case(&ws, from, to)?;
        match told {
            true => rename_file(&ws.dir, &rp(from), rp(to)).await?,
            false => refresh_pending(&ws.dir).await?,
        }

        let committed = commit_all(&mut ws).await?;
        let committed_tree = ws.repo.tree(committed.commit_id).await?;
        assert!(committed_tree.get(to).is_some() && committed_tree.get(from).is_none(), "{committed_tree:?}");
        assert_eq!(committed.new_file_ids, new_file_ids);
        assert_eq!(renames(&committed.posted), expected_renames);
        Ok(())
    }
}

/// A renamed folder far deeper than anyone makes, committed on a tokio worker's stack. A function that recursed once per
/// folder through boxed futures overflowed that stack at a few hundred folders in debug builds; an overflow aborts the
/// test's process, which nextest reports as `SIGABRT`.
mod deep {
    use super::*;

    /// The longest path the system takes: Linux's `PATH_MAX`, and macOS's. Windows takes longer ones, as `std` passes
    /// long paths on with `\\?\`.
    const MAX_PATH: usize = if cfg!(target_os = "macos") { 1024 } else { 4096 };

    /// The size of a tokio worker thread's stack.
    const STACK_SIZE: usize = 2 * 1024 * 1024;

    /// Runs the future `make` makes to its end on a new thread with a tokio worker's stack, and gives back what it gives.
    fn on_worker_stack<T, Fut>(make: impl FnOnce() -> Fut + Send + 'static) -> Result<T, anyhow::Error>
    where
        T: Send + 'static,
        Fut: Future<Output = Result<T, anyhow::Error>>,
    {
        let thread = std::thread::Builder::new()
            .stack_size(STACK_SIZE)
            .spawn(move || tokio::runtime::Builder::new_current_thread().enable_all().build()?.block_on(make()))?;
        thread.join().unwrap_or_else(|panic| std::panic::resume_unwind(panic))
    }

    async fn add_pending(ws: &TestWorkspace, path: &str, pending_file_type: PendingFileType, is_dir: bool) -> Result<(), anyhow::Error> {
        toasty::create!(PendingFile { path: rp(path), pending_file_type, is_dir, to_be_committed: true, workspace_id: WorkspaceId::default() })
            .exec(&mut open_workspace_db(&ws.dir).await?).await?;
        Ok(())
    }

    /// Folders named `d` as deep as the deepest file's absolute path allows, up to 2,048, renamed at the top; with a
    /// change to the file at the bottom or without. Everything under the rename is copied to its new path, one folder
    /// at a time.
    #[rstest::rstest]
    #[case::unchanged(false)]
    #[case::with_a_change_at_the_bottom(true)]
    fn a_renamed_deep_folder(#[case] change: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        on_worker_stack(move || async move {
            let mut ws = TestWorkspace::new().await?;
            // The limit is on the path once its links are followed, which can be longer than `ws.dir`: macOS's temporary
            // folder is under `/var`, a link to `/private/var`.
            let dir_len = std::fs::canonicalize(&ws.dir)?.as_os_str().len();
            let depth = ((MAX_PATH - 1 - dir_len - "/f.txt".len()) / 2).min(2048);
            assert!(depth > 400, "only {depth} folders deep");
            let folders = (1..=depth).map(|depth| vec!["d"; depth].join("/")).collect::<Vec<_>>();
            let deepest_file = format!("{}/f.txt", folders[depth - 1]);
            let parent = ws.repo.commit(ws.repo.main, &Tree::new().file("a.txt", "a").file(&deepest_file, "f")).await?;
            ws.reset_to(Parent::Commit(parent)).await?;

            // What `rename_file` and `refresh_pending` record, without their walks under the folder, which take minutes
            // this deep (they look up every path one folder at a time, and match it against the ignore rules of every
            // folder it's in)
            ws.rename("d", "e")?;
            let file_ids = ws.repo.file_ids(parent).await?;
            add_pending(&ws, "e", PendingFileType::Renamed { renamed_file_id: file_ids["d"] }, true).await?;
            let moved = |path: &str| format!("e{}", &path[1..]);
            let mut expected_pending = vec!["e/: Renamed from d/".to_owned()];
            if change {
                ws.write(&moved(&deepest_file), "changed")?;
                add_pending(&ws, &moved(&deepest_file), PendingFileType::Changed { changed_file_id: file_ids[&deepest_file] }, false).await?;
                expected_pending.push(format!("{}: Changed", moved(&deepest_file)));
            }
            assert_eq!(ws.pending().await?, expected_pending);

            // The oracle matches every path against the ignore rules of every folder it's in, which takes minutes this
            // deep, so the disk is compared with the commit instead: it's what was committed
            let expected_tree = Tree::new().file("a.txt", "a").file(&moved(&deepest_file), if change { "changed" } else { "f" });
            let committed = commit_checked_but_disk(&mut ws, &expected_tree).await?;
            assert_eq!(ws.pending().await?, Vec::<String>::new());
            assert_eq!(ws.disk_tree()?, expected_tree);
            let mut expected = folders.iter().map(|folder| moved(folder)).collect::<Vec<_>>();
            expected.extend([String::new(), moved(&deepest_file)]);
            expected.sort();
            assert_eq!(committed.new_file_ids, expected);
            assert_eq!(renames(&committed.posted), ["d -> e"]);
            let blobs = match change {
                true => HashSet::from([blob_id("changed")]),
                false => HashSet::new(),
            };
            assert_eq!(posted_blobs(&committed), blobs);
            Ok(())
        })
    }
}
