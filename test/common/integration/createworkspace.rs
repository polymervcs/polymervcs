//! `create_workspace`, against a mock server: it syncs the repository into a new folder, records the workspace there,
//! and writes the files of `main`'s latest commit.
//!
//! The server is a `TestRepo`: the mock answers the first sync with what the repository sends a client that never
//! synced (`server_sync`), and requests for blobs with the repository's blobs. Each test installs a `TestHome` and
//! saves a session for the mock server, which `create_workspace` reads.
//!
//! `sync_db`, which does the syncing, is tested on its own in `test/common/unit/client/syncdb.rs`.

use std::{
    collections::HashMap,
    path::{Path, PathBuf},
};

use common::{
    auth::{loginsession::LoginSession, user::User, validation::serverurl::ServerUrl},
    client::{sessionstore::save_session, workspace::create_workspace},
    db::{
        blob::{Blob, BlobId},
        branch::Branch,
        onetomany::branchparents::Parent,
        user::UserId,
    },
    get_workspace, open_workspace_db,
    paths::{blobs_dir, db_path, workspace_absolute_path, workspace_db_path},
    testing::{
        TestHome, TestRepo, Tree,
        sync::{server_sync, sync_frame},
        workspace::disk_tree,
    },
    workspace::{manytomany::pendingfile::PendingFile, op::pending::refresh_pending},
};
use rstest::rstest;
use serde::Deserialize;
use serde_json::json;
use tempfile::TempDir;
use uuid::Uuid;
use wiremock::{
    Mock, MockServer, Request, Respond, ResponseTemplate,
    matchers::{body_json, header, method, path},
};

/// The name of the workspace folder each test makes.
const NAME: &str = "ws";

/// The access token of the session saved for the mock server, which every request must carry.
const TOKEN: &str = "access";

/// The signed in user, whom the workspace is recorded as belonging to.
fn user_id() -> UserId {
    UserId(Uuid::from_u128(7))
}

/// A session far from expiry, so it's used as it is.
fn session() -> LoginSession {
    LoginSession {
        access_token: TOKEN.to_owned(),
        token_type: "bearer".to_owned(),
        expires_at: "2100-01-01T00:00:00Z".parse().unwrap(),
        refresh_token: "refresh".to_owned(),
        user: User { id: user_id(), ..User::default() },
    }
}

fn server_url(server: &MockServer) -> ServerUrl {
    ServerUrl::try_new(server.address().to_string()).unwrap()
}

#[derive(Deserialize)]
struct BlobIdsArgs {
    blob_ids: Vec<BlobId>,
}

/// Answers as the server does: a frame for each blob asked for that it has, in the order asked.
struct BlobServer(HashMap<BlobId, Blob>);

impl Respond for BlobServer {
    fn respond(&self, request: &Request) -> ResponseTemplate {
        let Ok(args) = serde_json::from_slice::<BlobIdsArgs>(&request.body) else {
            return ResponseTemplate::new(400);
        };
        let body = args.blob_ids.iter()
            .filter_map(|blob_id| self.0.get(blob_id))
            .flat_map(|blob| Blob::encode_frame(&blob.bytes))
            .collect::<Vec<u8>>();
        ResponseTemplate::new(200).set_body_bytes(body)
    }
}

/// Mounts the first sync, answered with `response` and expected `syncs` times, as the client should send it.
async fn answer_sync(server: &MockServer, response: ResponseTemplate, syncs: u64) {
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .and(header("authorization", format!("Bearer {TOKEN}")))
        .and(body_json(json!({ "since_revision": 0 })))
        .respond_with(response)
        .expect(syncs)
        .mount(server).await;
}

/// A mock server for `repo`, expecting `syncs` first syncs, and answering any requests for its blobs.
async fn serve(repo: &mut TestRepo, syncs: u64) -> Result<MockServer, anyhow::Error> {
    let server = MockServer::start().await;
    let response = ResponseTemplate::new(200).set_body_bytes(sync_frame(server_sync(&mut repo.db, 0).await?));
    answer_sync(&server, response, syncs).await;
    serve_blobs(&server, repo).await;
    Ok(server)
}

/// Mounts on `server` an answer to any requests for `repo`'s blobs.
async fn serve_blobs(server: &MockServer, repo: &TestRepo) {
    let blobs = repo.blobs().into_iter().map(|blob| (blob.blob_id, blob)).collect();
    Mock::given(method("POST"))
        .and(path("/api/v1/blobs"))
        .and(header("authorization", format!("Bearer {TOKEN}")))
        .respond_with(BlobServer(blobs))
        .mount(server).await;
}

/// A folder to make workspaces in, with the session for `server` saved.
struct Root {
    temp_dir: TempDir,
    url: ServerUrl,
}

impl Root {
    async fn signed_in(server: &MockServer) -> Result<Self, anyhow::Error> {
        common::install_crypto_provider();
        let url = server_url(server);
        save_session(&url, &session()).await?;
        Ok(Root { temp_dir: tempfile::tempdir()?, url })
    }

    fn path(&self) -> &Path {
        self.temp_dir.path()
    }

    /// The workspace folder `create` makes.
    fn workspace_dir(&self) -> PathBuf {
        self.path().join(NAME)
    }

    async fn create(&self) -> Result<(), anyhow::Error> {
        create_workspace(&self.url, &NAME.to_owned(), self.path()).await
    }
}

/// The pending files after refreshing them, which is none for a workspace with its working commit's files.
async fn pending_after_refresh(workspace_dir: &Path) -> Result<Vec<PendingFile>, anyhow::Error> {
    let workspace_dir = workspace_dir.to_path_buf();
    refresh_pending(&workspace_dir).await?;
    Ok(PendingFile::all().exec(&mut open_workspace_db(&workspace_dir).await?).await?)
}

/// Every file and folder under `dir`, `.pvcs` included, as paths relative to it.
fn everything_in(dir: &Path) -> Result<Vec<PathBuf>, anyhow::Error> {
    let mut paths = vec![];
    let mut folders = vec![dir.to_path_buf()];
    while let Some(folder) = folders.pop() {
        for entry in std::fs::read_dir(folder)? {
            let path = entry?.path();
            if path.is_dir() {
                folders.push(path.clone());
            }
            paths.push(path.strip_prefix(dir)?.to_path_buf());
        }
    }
    paths.sort();
    Ok(paths)
}

/// Bytes enough to be split into several blobs, which differ from each other.
fn several_blobs() -> Vec<u8> {
    (0..5000u32).map(|i| (i * 7 % 251) as u8).collect()
}

/// A tree with nested files, an empty file, empty folders and a file of several blobs.
fn tree() -> Tree {
    Tree::new()
        .file("a.txt", "a")
        .file("dir/b.txt", "b")
        .file("dir/sub/c.txt", "c")
        .file("empty.txt", "")
        .file("big.bin", several_blobs())
        .dir("empty")
        .dir("dir/empty/too")
}

#[tokio::test]
async fn writes_the_files_of_mains_latest_commit_and_records_the_workspace_on_it() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut repo = TestRepo::new().await?;
    repo.commit(repo.main, &Tree::new().file("old.txt", "old")).await?;
    let latest = repo.commit(repo.main, &tree()).await?;
    // Another branch's commit isn't what the workspace works from
    let feature = repo.branch("feature", Parent::Commit(latest)).await?;
    repo.commit(feature, &Tree::new().file("feature.txt", "feature")).await?;
    let server = serve(&mut repo, 1).await?;
    let root = Root::signed_in(&server).await?;

    root.create().await?;

    server.verify().await;
    let workspace_dir = root.workspace_dir();
    assert_eq!(disk_tree(&workspace_dir)?, tree());
    let workspace = get_workspace(&mut open_workspace_db(&workspace_dir).await?).await?;
    assert_eq!(workspace.working_parent, Parent::Commit(latest));
    assert_eq!(workspace.user_id, user_id());
    assert_eq!(workspace.server_url, root.url);
    assert!(workspace.active_merge.is_none());
    for blob in repo.blobs() {
        assert_eq!(std::fs::read(blobs_dir(&workspace_dir).join(blob.blob_id.path()))?, blob.bytes);
    }
    assert!(pending_after_refresh(&workspace_dir).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn a_repository_with_no_commits_makes_an_empty_workspace_on_main() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut repo = TestRepo::new().await?;
    let server = serve(&mut repo, 1).await?;
    let root = Root::signed_in(&server).await?;

    root.create().await?;

    server.verify().await;
    let workspace_dir = root.workspace_dir();
    assert_eq!(disk_tree(&workspace_dir)?, Tree::new());
    let workspace = get_workspace(&mut open_workspace_db(&workspace_dir).await?).await?;
    assert_eq!(workspace.working_parent, Parent::Branch(repo.main));
    assert!(pending_after_refresh(&workspace_dir).await?.is_empty());
    // Nothing to download, so nothing asked for
    let requests = server.received_requests().await.expect("requests are recorded");
    assert!(requests.iter().all(|request| request.url.path() != "/api/v1/blobs"));
    Ok(())
}

/// The server lets the root branch be renamed. The workspace still starts on its latest commit, not on a branch named
/// `main` made from it (whose full name is `trunk/main`). It used to panic with `Main Branch not found`.
#[rstest]
#[tokio::test]
async fn starts_on_the_root_branch_when_it_has_been_renamed(#[values(false, true)] child_named_main: bool) -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut repo = TestRepo::new().await?;
    let latest = repo.commit(repo.main, &tree()).await?;
    Branch::update_by_branch_id(repo.main).name("trunk").exec(&mut repo.db).await?;
    if child_named_main {
        let child = repo.branch("main", Parent::Commit(latest)).await?;
        repo.commit(child, &Tree::new().file("child.txt", "child")).await?;
    }
    let server = serve(&mut repo, 1).await?;
    let root = Root::signed_in(&server).await?;

    root.create().await?;

    server.verify().await;
    let workspace_dir = root.workspace_dir();
    assert_eq!(disk_tree(&workspace_dir)?, tree());
    let workspace = get_workspace(&mut open_workspace_db(&workspace_dir).await?).await?;
    assert_eq!(workspace.working_parent, Parent::Commit(latest));
    assert_eq!(workspace.name, NAME, "it's named after its folder");
    assert!(pending_after_refresh(&workspace_dir).await?.is_empty());
    Ok(())
}

#[tokio::test]
async fn makes_the_folders_the_workspace_goes_in() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut repo = TestRepo::new().await?;
    repo.commit(repo.main, &tree()).await?;
    let server = serve(&mut repo, 1).await?;
    let root = Root::signed_in(&server).await?;
    let parent = root.path().join("not/there/yet");

    create_workspace(&root.url, &NAME.to_owned(), &parent).await?;

    server.verify().await;
    assert_eq!(disk_tree(&parent.join(NAME))?, tree());
    Ok(())
}

#[tokio::test]
async fn an_empty_folder_becomes_the_workspace() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut repo = TestRepo::new().await?;
    repo.commit(repo.main, &tree()).await?;
    let server = serve(&mut repo, 1).await?;
    let root = Root::signed_in(&server).await?;
    std::fs::create_dir(root.workspace_dir())?;

    root.create().await?;

    server.verify().await;
    assert_eq!(disk_tree(&root.workspace_dir())?, tree());
    assert!(pending_after_refresh(&root.workspace_dir()).await?.is_empty());
    Ok(())
}

/// A folder with anything in it is refused, so no file of the person's is written over or mixed in with the workspace.
#[rstest]
#[case::a_file(&["notes.txt"], &[])]
#[case::a_file_at_a_path_the_commit_has(&["a.txt"], &[])]
#[case::a_hidden_file(&[".hidden"], &[])]
#[case::an_empty_folder(&[], &["empty"])]
#[case::a_pvcs_folder_with_no_database(&[], &[".pvcs/blobs"])]
#[tokio::test]
async fn a_folder_that_isnt_empty_is_refused_before_anything_is_asked_or_changed(
    #[case] files: &[&str],
    #[case] folders: &[&str],
) -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut repo = TestRepo::new().await?;
    repo.commit(repo.main, &tree()).await?;
    let server = serve(&mut repo, 0).await?;
    let root = Root::signed_in(&server).await?;
    std::fs::create_dir(root.workspace_dir())?;
    for folder in folders {
        std::fs::create_dir_all(root.workspace_dir().join(folder))?;
    }
    for file in files {
        std::fs::write(root.workspace_dir().join(file), "mine")?;
    }
    let before = everything_in(root.path())?;

    let err = root.create().await.expect_err("refused");

    assert_eq!(err.to_string(), format!("{NAME} isn't empty: a workspace can only be created in a new or empty folder"));
    server.verify().await;
    assert_eq!(everything_in(root.path())?, before);
    for file in files {
        assert_eq!(std::fs::read_to_string(root.workspace_dir().join(file))?, "mine");
    }
    Ok(())
}

#[tokio::test]
async fn not_signed_in_to_the_server_makes_nothing() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    common::install_crypto_provider();
    let mut repo = TestRepo::new().await?;
    let server = serve(&mut repo, 0).await?;
    let root = tempfile::tempdir()?;
    let url = server_url(&server);

    let err = create_workspace(&url, &NAME.to_owned(), root.path()).await.expect_err("not signed in");

    assert_eq!(err.to_string(), format!("You are not signed in to {url}"));
    server.verify().await;
    assert_eq!(everything_in(root.path())?, Vec::<PathBuf>::new());
    Ok(())
}

mod an_existing_workspace {
    use super::*;

    /// Where in a workspace folder a database goes.
    type DatabasePath = fn(&Path) -> PathBuf;
    const REPOSITORY: DatabasePath = db_path;
    const WORKSPACE: DatabasePath = workspace_db_path;

    /// Writes a file where each of `existing` goes in the workspace folder, with a file of the person's beside them.
    async fn existing(root: &Root, existing: &[DatabasePath]) -> Result<(), anyhow::Error> {
        let workspace_dir = root.workspace_dir();
        std::fs::create_dir_all(&workspace_dir)?;
        std::fs::write(workspace_dir.join("mine.txt"), "mine")?;
        for path in existing {
            let path = path(&workspace_dir);
            std::fs::create_dir_all(path.parent().unwrap())?;
            std::fs::write(path, "not a database, but there")?;
        }
        Ok(())
    }

    async fn assert_refused(root: &Root) -> Result<(), anyhow::Error> {
        let err = root.create().await.expect_err("refused");
        assert_eq!(err.to_string(), format!("A version control repo already seems to exist at {NAME}"));
        Ok(())
    }

    #[rstest]
    #[case::its_repository(&[REPOSITORY])]
    #[case::its_workspace_database(&[WORKSPACE])]
    #[case::both(&[REPOSITORY, WORKSPACE])]
    #[tokio::test]
    async fn is_refused_before_anything_is_asked_or_changed(#[case] paths: &[DatabasePath]) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut repo = TestRepo::new().await?;
        repo.commit(repo.main, &tree()).await?;
        let server = serve(&mut repo, 0).await?;
        let root = Root::signed_in(&server).await?;
        existing(&root, paths).await?;
        let before = everything_in(root.path())?;

        assert_refused(&root).await?;

        server.verify().await;
        assert_eq!(everything_in(root.path())?, before);
        assert_eq!(std::fs::read_to_string(root.workspace_dir().join("mine.txt"))?, "mine");
        for path in paths {
            assert_eq!(std::fs::read_to_string(path(&root.workspace_dir()))?, "not a database, but there");
        }
        Ok(())
    }

    #[tokio::test]
    async fn made_by_an_earlier_create_is_refused_and_kept() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut repo = TestRepo::new().await?;
        let latest = repo.commit(repo.main, &tree()).await?;
        let server = serve(&mut repo, 1).await?;
        let root = Root::signed_in(&server).await?;
        root.create().await?;
        std::fs::write(root.workspace_dir().join("a.txt"), "changed")?;

        assert_refused(&root).await?;

        server.verify().await;
        assert_eq!(disk_tree(&root.workspace_dir())?, tree().file("a.txt", "changed"));
        let workspace = get_workspace(&mut open_workspace_db(&root.workspace_dir()).await?).await?;
        assert_eq!(workspace.working_parent, Parent::Commit(latest));
        Ok(())
    }
}

/// When something fails once the workspace folder is being made, `create_workspace` gives the error and leaves the
/// folder as it found it: deleted if it wasn't there, empty if it was. So creating the workspace again isn't refused as
/// one already there. Each test runs both ways (`existed`).
mod a_failure {
    use common::db::file::FileEntry;

    use super::*;

    /// Makes the empty workspace folder first, if it `existed`.
    fn make_folder(root: &Root, existed: bool) -> Result<(), anyhow::Error> {
        if existed {
            std::fs::create_dir(root.workspace_dir())?;
        }
        Ok(())
    }

    /// The folder is as it was before the create: empty if it `existed`, and not there if not.
    fn assert_as_it_was(root: &Root, existed: bool) -> Result<(), anyhow::Error> {
        let expected = match existed {
            true => vec![PathBuf::from(NAME)],
            false => vec![],
        };
        assert_eq!(everything_in(root.path())?, expected);
        Ok(())
    }

    /// A mock server for `repo` that answers the first sync with `response`, once, and has `repo`'s blobs.
    async fn answering(repo: &TestRepo, response: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        answer_sync(&server, response, 1).await;
        serve_blobs(&server, repo).await;
        server
    }

    /// Creates the workspace again from `repo`, once what made the first attempt fail is gone, and checks it's whole.
    async fn assert_created_again(root: Root, repo: &mut TestRepo, expected: Tree) -> Result<(), anyhow::Error> {
        let server = serve(repo, 1).await?;
        let root = Root { url: server_url(&server), ..root };
        save_session(&root.url, &session()).await?;
        root.create().await?;
        server.verify().await;
        assert_eq!(disk_tree(&root.workspace_dir())?, expected);
        assert!(pending_after_refresh(&root.workspace_dir()).await?.is_empty());
        Ok(())
    }

    #[rstest]
    #[case::refused(ResponseTemplate::new(500))]
    #[case::not_a_sync_response(ResponseTemplate::new(200).set_body_bytes("not a sync response"))]
    #[tokio::test]
    async fn of_the_sync(#[case] response: ResponseTemplate, #[values(false, true)] existed: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut repo = TestRepo::new().await?;
        repo.commit(repo.main, &tree()).await?;
        let server = answering(&repo, response).await;
        let root = Root::signed_in(&server).await?;
        make_folder(&root, existed)?;

        root.create().await.expect_err("the sync fails");

        server.verify().await;
        assert_as_it_was(&root, existed)?;
        assert_created_again(root, &mut repo, tree()).await
    }

    /// A file that can't be written fails the whole create, though every other file is written first. Here the server
    /// sends the folder `dir` as a file, so `dir` and `dir/b.txt` can't both be written; which one fails depends on
    /// which is written first.
    #[rstest]
    #[tokio::test]
    async fn to_write_a_file(#[values(false, true)] existed: bool) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut repo = TestRepo::new().await?;
        repo.commit(repo.main, &tree()).await?;
        let mut response = server_sync(&mut repo.db, 0).await?;
        let blob_id = repo.blobs()[0].blob_id;
        let dir = response.committed_files.iter_mut()
            .find(|committed_file| committed_file.path == "dir")
            .expect("the commit has dir");
        dir.entry.0 = FileEntry::File(vec![blob_id]);
        let server = answering(&repo, ResponseTemplate::new(200).set_body_bytes(sync_frame(response))).await;
        let root = Root::signed_in(&server).await?;
        make_folder(&root, existed)?;

        let err = root.create().await.expect_err("dir or dir/b.txt can't be written");

        let dir = workspace_absolute_path(&root.workspace_dir(), &["dir".to_owned()]);
        assert!(format!("{err:#}").starts_with(&format!("Couldn't write {}", dir.display())), "{err:#}");
        server.verify().await;
        assert_as_it_was(&root, existed)?;
        assert_created_again(root, &mut repo, tree()).await
    }
}

/// The `.pvcs` folder is hidden on Windows, where a leading `.` doesn't hide it.
#[cfg(windows)]
#[tokio::test]
async fn hides_the_pvcs_folder() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let mut repo = TestRepo::new().await?;
    let server = serve(&mut repo, 1).await?;
    let root = Root::signed_in(&server).await?;

    root.create().await?;

    assert!(hf::is_hidden(common::paths::root_dir(&root.workspace_dir()))?);
    Ok(())
}
