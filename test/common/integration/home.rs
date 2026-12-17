//! Checks that the client functions that read the local config or a session use the ones `TestHome` installs.

use common::{
    auth::{loginsession::LoginSession, validation::serverurl::ServerUrl},
    client::{
        diff::{DiffBase, open_diff_tool},
        merge::run_merge_tool,
        refresh::ensure_fresh_session,
        sessionstore::save_session,
        signout::signout,
    },
    localconfig::{
        difftool::DiffTool,
        localconfig::{GuiState, LocalConfig, SignedInState},
        mergetool::MergeTool,
    },
    testing::{TestHome, TestWorkspace, Tree, workspace::TEST_SERVER_URL, rp},
};

fn server_url() -> ServerUrl {
    ServerUrl::try_new(TEST_SERVER_URL).unwrap()
}

fn signed_in(server_url: ServerUrl) -> GuiState {
    GuiState::SignedIn(SignedInState { server_url, gui_view: Default::default() })
}

#[tokio::test]
async fn signout_deletes_the_session_and_signs_the_gui_out() -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    let workspaces = vec!["/some/workspace".into()];
    home.write_config(&LocalConfig { gui_state: signed_in(server_url()), workspaces: workspaces.clone(), ..LocalConfig::default() })?;
    save_session(&server_url(), &LoginSession::default()).await?;

    signout(&server_url()).await?;
    assert_eq!(home.secret(&server_url())?, None);
    assert_eq!(home.config()?, LocalConfig { gui_state: GuiState::SignedOut, workspaces, ..LocalConfig::default() });
    Ok(())
}

#[tokio::test]
async fn ensure_fresh_session_loads_the_session_from_the_mock_keyring() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let err = ensure_fresh_session(&server_url()).await.unwrap_err();
    assert_eq!(err.to_string(), "You are not signed in to 127.0.0.1:1");

    // Far from expiry, so it's returned without a request (nothing answers at TEST_SERVER_URL)
    let session = LoginSession {
        access_token: "access".to_owned(),
        expires_at: jiff::Timestamp::now() + jiff::SignedDuration::from_hours(1),
        ..LoginSession::default()
    };
    save_session(&server_url(), &session).await?;
    assert_eq!(ensure_fresh_session(&server_url()).await?, session);
    Ok(())
}

#[tokio::test]
async fn run_merge_tool_reads_the_merge_tool_from_the_test_config() -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;

    let err = run_merge_tool(&ws.dir, &rp("a.txt")).await.err().unwrap();
    assert_eq!(err.to_string(), format!("No merge tool is set in {}", home.config_path.display()));

    // With a merge tool set, it gets as far as the workspace, which has no merge
    home.write_config(&LocalConfig { merge_tool: Some(MergeTool::Meld), ..LocalConfig::default() })?;
    let err = run_merge_tool(&ws.dir, &rp("a.txt")).await.err().unwrap();
    assert_eq!(err.to_string(), "No active merge");
    Ok(())
}

#[tokio::test]
async fn open_diff_tool_reads_the_diff_tool_from_the_test_config() -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
    let paths = [rp("a.txt")];

    let err = open_diff_tool(&ws.dir, &paths, DiffBase::Committed).await.unwrap_err();
    assert_eq!(err.to_string(), "No diff tool is set. Choose one in Settings.");

    // With a diff tool set, it gets as far as the workspace, where nothing is pending
    home.write_config(&LocalConfig { diff_tool: Some(DiffTool::Meld), ..LocalConfig::default() })?;
    let err = open_diff_tool(&ws.dir, &paths, DiffBase::Committed).await.unwrap_err();
    assert_eq!(err.to_string(), "No pending change found for a.txt");
    Ok(())
}
