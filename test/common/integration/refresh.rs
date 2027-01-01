//! `ensure_fresh_session`, against a mock server: when it refreshes a session, and what it does when the refresh
//! fails (a 401 signs out, anything else keeps the session to try again).

use std::sync::Arc;

use common::{
    auth::{CLIENT_REFRESH_CHECK_INTERVAL, loginsession::LoginSession, validation::serverurl::ServerUrl},
    client::{
        refresh::{ensure_fresh_session, ensure_fresh_session_at},
        sessionstore::{load_session, save_session},
    },
    localconfig::{
        localconfig::{GuiState, LocalConfig, SignedInState},
        mergetool::MergeTool,
    },
    testing::{TestHome, workspace::TEST_SERVER_URL},
};
use jiff::{SignedDuration, Timestamp};
use rstest::rstest;
use serde_json::json;
use wiremock::{
    Mock, MockBuilder, MockServer, ResponseTemplate,
    matchers::{body_json, header, method, path},
};

/// When the saved session's access token expires. Long ago, so a check against the real time would always refresh.
fn expires_at() -> Timestamp {
    "2000-01-01T00:00:00Z".parse().unwrap()
}

/// How long before expiry a session is refreshed.
fn interval() -> SignedDuration {
    SignedDuration::try_from(CLIENT_REFRESH_CHECK_INTERVAL).unwrap()
}

fn saved_session(expires_at: Timestamp) -> LoginSession {
    LoginSession {
        access_token: "old access".to_owned(),
        expires_at,
        refresh_token: "old refresh".to_owned(),
        ..LoginSession::default()
    }
}

fn refreshed_session(expires_at: Timestamp) -> LoginSession {
    LoginSession {
        access_token: "new access".to_owned(),
        expires_at: expires_at + SignedDuration::from_hours(1),
        refresh_token: "new refresh".to_owned(),
        ..LoginSession::default()
    }
}

/// Matches a refresh of `saved_session`: its access token as the bearer, its refresh token in the body.
fn refresh_request() -> MockBuilder {
    Mock::given(method("POST"))
        .and(path("/api/v1/refresh"))
        .and(header("authorization", "Bearer old access"))
        .and(body_json(json!({ "refresh_token": "old refresh" })))
}

/// A mock server that answers a refresh of `saved_session(expires_at)` with `refreshed_session(expires_at)`, and
/// expects `refreshes` of them. Any other request gets a 404.
async fn refresh_server(expires_at: Timestamp, refreshes: u64) -> MockServer {
    let server = MockServer::start().await;
    refresh_request()
        .respond_with(ResponseTemplate::new(200).set_body_json(refreshed_session(expires_at)))
        .expect(refreshes)
        .mount(&server)
        .await;
    server
}

fn server_url(server: &MockServer) -> ServerUrl {
    ServerUrl::try_new(server.address().to_string()).unwrap()
}

#[rstest]
#[case::an_hour_before_expiry(SignedDuration::from_hours(1), false)]
#[case::just_before_the_interval(interval() + SignedDuration::from_nanos(1), false)]
#[case::at_the_interval(interval(), true)]
#[case::a_second_before_expiry(SignedDuration::from_secs(1), true)]
#[case::at_expiry(SignedDuration::ZERO, true)]
#[case::an_hour_after_expiry(-SignedDuration::from_hours(1), true)]
#[tokio::test]
async fn ensure_fresh_session_at_refreshes_from_the_interval_before_expiry(
    #[case] time_left: SignedDuration,
    #[case] refreshes: bool,
) -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let server = refresh_server(expires_at(), refreshes.into()).await;
    save_session(&server_url(&server), &saved_session(expires_at())).await?;

    let session = ensure_fresh_session_at(&server_url(&server), expires_at() - time_left).await?;

    let expected = if refreshes { refreshed_session(expires_at()) } else { saved_session(expires_at()) };
    assert_eq!(session, expected);
    assert_eq!(load_session(&server_url(&server)).await?, Some(expected));
    server.verify().await;
    Ok(())
}

#[tokio::test]
async fn ensure_fresh_session_refreshes_a_session_that_expired_by_the_real_clock() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    // `home.rs` checks the other side: a session an hour from expiry isn't refreshed
    let expires_at = Timestamp::now() - SignedDuration::from_hours(1);
    let server = refresh_server(expires_at, 1).await;
    save_session(&server_url(&server), &saved_session(expires_at)).await?;

    assert_eq!(ensure_fresh_session(&server_url(&server)).await?, refreshed_session(expires_at));
    server.verify().await;
    Ok(())
}

/// The server ends a session whose refresh token is used twice.
#[tokio::test]
async fn calls_at_the_same_time_refresh_it_once() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let expires_at = Timestamp::now();
    let server = refresh_server(expires_at, 1).await;
    let url = server_url(&server);
    save_session(&url, &saved_session(expires_at)).await?;

    let sessions = tokio::try_join!(ensure_fresh_session(&url), ensure_fresh_session(&url), ensure_fresh_session(&url))?;
    assert_eq!(sessions, (refreshed_session(expires_at), refreshed_session(expires_at), refreshed_session(expires_at)));
    server.verify().await;
    Ok(())
}

/// An error the server sends for a refresh it refuses, with its message as the server's `ErrorPayload` has it.
fn refused(status: u16) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "message": "Refresh refused", "code": status }))
}

/// A mock server that answers `refreshes` refreshes of `saved_session` with `response`.
async fn refusing_server(response: ResponseTemplate, refreshes: u64) -> MockServer {
    let server = MockServer::start().await;
    refresh_request().respond_with(response).expect(refreshes).mount(&server).await;
    server
}

/// The GUI signed in to `server_url`.
fn signed_in(server_url: ServerUrl) -> GuiState {
    GuiState::SignedIn(SignedInState { server_url, gui_view: Default::default() })
}

/// A config with the GUI in `gui_state`, and other settings a sign out must keep.
fn config(gui_state: GuiState) -> LocalConfig {
    LocalConfig {
        gui_state,
        workspaces: vec!["/some/workspace".into()],
        merge_tool: Some(MergeTool::Meld),
        ..LocalConfig::default()
    }
}

/// The time `ensure_fresh_session_at` is asked at: past the saved session's expiry, so it refreshes.
fn after_expiry() -> Timestamp {
    expires_at() + SignedDuration::from_hours(1)
}

fn expired_message(server: &MockServer) -> String {
    format!("Your session for {} has expired. Please sign in again.", server.address())
}

#[tokio::test]
async fn a_401_deletes_the_session_and_signs_out_the_gui_on_that_server() -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    let server = refusing_server(refused(401), 1).await;
    let url = server_url(&server);
    home.write_config(&config(signed_in(url.clone())))?;
    save_session(&url, &saved_session(expires_at())).await?;
    // Another server's session isn't touched
    let other_url = ServerUrl::try_new(TEST_SERVER_URL)?;
    save_session(&other_url, &saved_session(expires_at())).await?;

    let err = ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert_eq!(err.to_string(), expired_message(&server));
    assert_eq!(home.secret(&url)?, None);
    assert_eq!(load_session(&other_url).await?, Some(saved_session(expires_at())));
    assert_eq!(home.config()?, config(GuiState::SignedOut));
    server.verify().await;
    Ok(())
}

#[rstest]
#[case::signed_in_to_another_server(Some(config(signed_in(ServerUrl::try_new(TEST_SERVER_URL).unwrap()))))]
#[case::signed_out(Some(config(GuiState::SignedOut)))]
#[case::no_config(None)]
#[tokio::test]
async fn a_401_leaves_a_gui_that_is_not_on_that_server_as_it_is(#[case] before: Option<LocalConfig>) -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    let server = refusing_server(refused(401), 1).await;
    let url = server_url(&server);
    if let Some(before) = &before {
        home.write_config(before)?;
    }
    save_session(&url, &saved_session(expires_at())).await?;

    let err = ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert_eq!(err.to_string(), expired_message(&server));
    assert_eq!(home.secret(&url)?, None);
    // Reading the config writes a missing one with the defaults, as the client does
    assert_eq!(home.config()?, before.unwrap_or_default());
    server.verify().await;
    Ok(())
}

#[tokio::test]
async fn after_a_401_the_next_call_is_not_signed_in_and_sends_nothing() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let server = refusing_server(refused(401), 1).await;
    let url = server_url(&server);
    save_session(&url, &saved_session(expires_at())).await?;

    ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    let err = ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert_eq!(err.to_string(), format!("You are not signed in to {}", server.address()));
    server.verify().await;
    Ok(())
}

#[tokio::test]
async fn a_401_whose_session_cannot_be_deleted_gives_the_keyring_error_and_leaves_the_gui_signed_in() -> Result<(), anyhow::Error> {
    let home = Arc::new(TestHome::install()?);
    let server = MockServer::start().await;
    let url = server_url(&server);
    home.write_config(&config(signed_in(url.clone())))?;
    save_session(&url, &saved_session(expires_at())).await?;
    // The session was loaded before the request, so the keyring call this fails is the delete
    let responder = {
        let (home, url) = (home.clone(), url.clone());
        move |_: &wiremock::Request| {
            home.fail_next(&url, keyring_core::Error::PlatformFailure("the mock failed".into())).unwrap();
            refused(401)
        }
    };
    refresh_request().respond_with(responder).expect(1).mount(&server).await;

    let err = ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert!(matches!(err.downcast_ref(), Some(keyring_core::Error::PlatformFailure(_))), "{err:#}");
    assert_eq!(load_session(&url).await?, Some(saved_session(expires_at())));
    assert_eq!(home.config()?, config(signed_in(url)));
    server.verify().await;
    Ok(())
}

#[rstest]
#[case::bad_request(400, "client error (400 Bad Request)")]
#[case::forbidden(403, "client error (403 Forbidden)")]
#[case::not_found(404, "client error (404 Not Found)")]
#[case::internal_server_error(500, "server error (500 Internal Server Error)")]
#[case::bad_gateway(502, "server error (502 Bad Gateway)")]
#[case::service_unavailable(503, "server error (503 Service Unavailable)")]
#[tokio::test]
async fn any_other_error_status_keeps_the_session_and_the_gui_signed_in(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    let server = refusing_server(refused(status), 1).await;
    let url = server_url(&server);
    home.write_config(&config(signed_in(url.clone())))?;
    save_session(&url, &saved_session(expires_at())).await?;

    let err = ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert_eq!(err.to_string(), format!("HTTP status {reason} for url (http://{}/api/v1/refresh)", server.address()));
    assert_eq!(load_session(&url).await?, Some(saved_session(expires_at())));
    assert_eq!(home.config()?, config(signed_in(url)));
    server.verify().await;
    Ok(())
}

#[tokio::test]
async fn after_a_500_the_next_call_refreshes_again() -> Result<(), anyhow::Error> {
    let _home = TestHome::install()?;
    let server = MockServer::start().await;
    refresh_request().respond_with(refused(500)).up_to_n_times(1).expect(1).mount(&server).await;
    refresh_request()
        .respond_with(ResponseTemplate::new(200).set_body_json(refreshed_session(expires_at())))
        .expect(1)
        .mount(&server)
        .await;
    let url = server_url(&server);
    save_session(&url, &saved_session(expires_at())).await?;

    ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert_eq!(ensure_fresh_session_at(&url, after_expiry()).await?, refreshed_session(expires_at()));
    assert_eq!(load_session(&url).await?, Some(refreshed_session(expires_at())));
    server.verify().await;
    Ok(())
}

#[rstest]
#[case::empty(ResponseTemplate::new(200))]
#[case::not_a_session(ResponseTemplate::new(200).set_body_json(json!({ "message": "hello" })))]
#[case::not_json(ResponseTemplate::new(200).set_body_string("<html></html>"))]
#[tokio::test]
async fn a_success_that_is_not_a_session_keeps_the_saved_one(#[case] response: ResponseTemplate) -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    let server = refusing_server(response, 1).await;
    let url = server_url(&server);
    home.write_config(&config(signed_in(url.clone())))?;
    save_session(&url, &saved_session(expires_at())).await?;

    let err = ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert!(err.downcast_ref::<reqwest::Error>().is_some_and(reqwest::Error::is_decode), "{err:#}");
    assert_eq!(load_session(&url).await?, Some(saved_session(expires_at())));
    assert_eq!(home.config()?, config(signed_in(url)));
    server.verify().await;
    Ok(())
}

#[tokio::test]
async fn a_server_that_cannot_be_reached_keeps_the_session() -> Result<(), anyhow::Error> {
    let home = TestHome::install()?;
    // Nothing listens on port 1
    let url = ServerUrl::try_new(TEST_SERVER_URL)?;
    home.write_config(&config(signed_in(url.clone())))?;
    save_session(&url, &saved_session(expires_at())).await?;

    let err = ensure_fresh_session_at(&url, after_expiry()).await.unwrap_err();
    assert!(err.downcast_ref::<reqwest::Error>().is_some_and(reqwest::Error::is_connect), "{err:#}");
    assert_eq!(load_session(&url).await?, Some(saved_session(expires_at())));
    assert_eq!(home.config()?, config(signed_in(url)));
    Ok(())
}
