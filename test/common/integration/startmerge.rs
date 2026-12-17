//! `merge_from_branch` and `merge_from_commit`, which start a merge only with nothing pending in the workspace. The
//! check comes before the server is asked, so these need no server; a `TestHome` keeps them off the real config and
//! keyring in case they go further. Then the server's refusal to let the user merge, against a mock server.

use common::{
    auth::{loginsession::LoginSession, validation::serverurl::ServerUrl},
    client::{
        merge::{merge_from_branch, merge_from_commit},
        sessionstore::save_session,
    },
    db::{commit::CommitId, onetomany::branchparents::Parent},
    testing::{TestHome, TestWorkspace, Tree, rp},
    workspace::op::pending::{refresh_pending, update_pending_file_to_be_committed},
};
use serde_json::json;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

const PENDING: &str = "Cannot start a merge while the workspace has pending changes";

fn tree() -> Tree {
    Tree::new().file("a.txt", "a").file("b/c.txt", "c")
}

/// A workspace on `main` with something to merge from: a commit on a branch named `incoming`, made from the
/// workspace's commit.
async fn with_incoming() -> Result<(TestWorkspace, CommitId), anyhow::Error> {
    let mut ws = TestWorkspace::with_tree(&tree()).await?;
    let commit = ws.working_commit().await?.expect("No commit");
    let incoming = ws.repo.branch("incoming", Parent::Commit(commit)).await?;
    let from = ws.repo.commit(incoming, &tree().file("n.txt", "n")).await?;
    Ok((ws, from))
}

#[tokio::test]
async fn from_a_commit_is_refused_with_a_pending_change() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let (ws, from) = with_incoming().await?;
    ws.write("a.txt", "local")?;
    refresh_pending(&ws.dir).await?;
    let err = merge_from_commit(&from, &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), PENDING);
    assert_eq!(ws.active_merge().await?, None);
    assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
    Ok(())
}

#[tokio::test]
async fn from_a_branch_is_refused_with_a_pending_change() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let (ws, _) = with_incoming().await?;
    ws.write("new.txt", "new")?;
    refresh_pending(&ws.dir).await?;
    let err = merge_from_branch(&"incoming".to_string(), &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), PENDING);
    assert_eq!(ws.active_merge().await?, None);
    Ok(())
}

#[tokio::test]
async fn a_change_not_to_be_committed_counts_too() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let (ws, from) = with_incoming().await?;
    ws.write("a.txt", "local")?;
    refresh_pending(&ws.dir).await?;
    update_pending_file_to_be_committed(&ws.dir, false, rp("a.txt")).await?;
    let err = merge_from_commit(&from, &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), PENDING);
    Ok(())
}

#[tokio::test]
async fn with_nothing_pending_it_goes_on_to_the_server() -> Result<(), anyhow::Error> {
    // Not signed in to the (missing) server, so it stops there, past the check
    let _home = TestHome::install()?;
    let (ws, from) = with_incoming().await?;
    let err = merge_from_commit(&from, &ws.dir).await.expect_err("The merge was started without a server");
    assert_ne!(err.to_string(), PENDING);
    assert_eq!(ws.active_merge().await?, None);
    Ok(())
}

/// The server refusing the user a merge gives its reason, as the user sees it, and nothing else is asked. It used to
/// give only the status and the URL.
#[tokio::test]
async fn the_servers_refusal_gives_its_reason() -> Result<(), anyhow::Error> {
    const FORBIDDEN: &str = "You do not have permission to do that";
    let _home = TestHome::install()?;
    let (ws, from) = with_incoming().await?;
    common::install_crypto_provider();
    let server = MockServer::start().await;
    Mock::given(any())
        .respond_with(ResponseTemplate::new(403).set_body_json(json!({ "message": FORBIDDEN, "code": 403 })))
        .expect(2)
        .mount(&server).await;
    let url = ServerUrl::try_new(server.address().to_string())?;
    ws.set_server_url(url.clone()).await?;
    let session = LoginSession {
        access_token: "access".to_owned(),
        token_type: "bearer".to_owned(),
        expires_at: "2100-01-01T00:00:00Z".parse()?,
        refresh_token: "refresh".to_owned(),
        ..LoginSession::default()
    };
    save_session(&url, &session).await?;

    let err = merge_from_commit(&from, &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), FORBIDDEN);
    let err = merge_from_branch(&"main/incoming".to_string(), &ws.dir).await.expect_err("The merge was started");
    assert_eq!(err.to_string(), FORBIDDEN);

    let paths: Vec<String> = server.received_requests().await.expect("requests are recorded").iter()
        .map(|request| format!("{} {}", request.method, request.url.path()))
        .collect();
    assert_eq!(paths, ["POST /api/v1/merge/start", "POST /api/v1/merge/start"]);
    assert_eq!(ws.active_merge().await?, None);
    server.verify().await;
    Ok(())
}
