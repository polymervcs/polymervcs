//! `ensure_fresh_session`: when it refreshes a session, against a mock server.

use common::{
    auth::{CLIENT_REFRESH_CHECK_INTERVAL, loginsession::LoginSession, validation::serverurl::ServerUrl},
    client::{
        refresh::{ensure_fresh_session, ensure_fresh_session_at},
        sessionstore::{load_session, save_session},
    },
    testing::TestHome,
};
use jiff::{SignedDuration, Timestamp};
use rstest::rstest;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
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

/// A mock server that answers a refresh of `saved_session(expires_at)` with `refreshed_session(expires_at)`, and
/// expects `refreshes` of them. Any other request gets a 404.
async fn refresh_server(expires_at: Timestamp, refreshes: u64) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/refresh"))
        .and(header("authorization", "Bearer old access"))
        .and(body_json(json!({ "refresh_token": "old refresh" })))
        .respond_with(ResponseTemplate::new(200).set_body_json(refreshed_session(expires_at)))
        .expect(refreshes)
        .mount(&server)
        .await;
    server
}

fn server_url(server: &MockServer) -> ServerUrl {
    ServerUrl::new(&server.address().to_string()).unwrap()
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
