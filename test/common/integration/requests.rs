//! The client's small requests, against a mock server: `heartbeat`, `revision`, `signin` and `find_users`. Each sends
//! one request and reads the answer, so these check what's sent, what comes back, and the errors.
//!
//! `open_and_update_db`, which asks for the revision and syncs when the server is ahead, is tested with `sync_db`, in
//! `test/common/unit/client/syncdb.rs`.

use common::{
    auth::{
        loginsession::LoginSession,
        user::User,
        validation::{email::Email, password::Password, serverurl::ServerUrl},
    },
    client::{
        findusers::find_users,
        heartbeat::heartbeat,
        revision::revision,
        sessionstore::{load_session, save_session},
        signin::signin,
    },
    db::user::UserId,
    testing::{TestHome, TestWorkspace, Tree, workspace::TEST_SERVER_URL},
};
use jiff::Timestamp;
use rstest::rstest;
use serde_json::json;
use uuid::Uuid;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, header, method, path},
};

fn server_url(server: &MockServer) -> ServerUrl {
    ServerUrl::try_new(server.address().to_string()).unwrap()
}

/// A server where nothing answers: nothing listens on port 1.
fn unreachable() -> ServerUrl {
    ServerUrl::try_new(TEST_SERVER_URL).unwrap()
}

/// The error for an error status without a message from `endpoint` on `server`. `reason` is the status as `reqwest`'s
/// `error_for_status` gives it (`client error (404 Not Found)`, say), or as `error_for_status_with_message` does
/// (`404 Not Found`).
fn status_error(server: &MockServer, reason: &str, endpoint: &str) -> String {
    format!("HTTP status {reason} for url (http://{}/api/v1/{endpoint})", server.address())
}

/// An error the server sends, with its message as the server's `ErrorPayload` has it.
fn refused(status: u16, message: &str) -> ResponseTemplate {
    ResponseTemplate::new(status).set_body_json(json!({ "message": message, "code": status }))
}

/// The headers of every request `server` was sent.
async fn authorization_headers(server: &MockServer) -> Vec<Option<String>> {
    server.received_requests().await.expect("requests are recorded").iter()
        .map(|request| request.headers.get("authorization").map(|value| value.to_str().unwrap().to_owned()))
        .collect()
}

fn is_connect_error(err: &anyhow::Error) -> bool {
    err.downcast_ref::<reqwest::Error>().is_some_and(reqwest::Error::is_connect)
}

fn is_decode_error(err: &anyhow::Error) -> bool {
    err.downcast_ref::<reqwest::Error>().is_some_and(reqwest::Error::is_decode)
}

mod heartbeat {
    use super::*;

    async fn heartbeat_server(response: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/heartbeat"))
            .respond_with(response)
            .expect(1)
            .mount(&server).await;
        server
    }

    /// The server answers with an empty 200.
    #[tokio::test]
    async fn a_200_is_the_response() -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = heartbeat_server(ResponseTemplate::new(200)).await;

        let response = heartbeat(&server_url(&server)).await?;

        assert_eq!(response.status(), 200);
        assert_eq!(response.text().await?, "");
        // Anyone may ask, signed in or not
        assert_eq!(authorization_headers(&server).await, [None]);
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn any_success_is_the_response() -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = heartbeat_server(ResponseTemplate::new(204)).await;

        assert_eq!(heartbeat(&server_url(&server)).await?.status(), 204);
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::not_found(404, "client error (404 Not Found)")]
    #[case::internal_server_error(500, "server error (500 Internal Server Error)")]
    #[case::bad_gateway(502, "server error (502 Bad Gateway)")]
    #[case::service_unavailable(503, "server error (503 Service Unavailable)")]
    #[tokio::test]
    async fn an_error_status_is_an_error(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = heartbeat_server(refused(status, "Down for maintenance")).await;

        let err = heartbeat(&server_url(&server)).await.unwrap_err();
        assert_eq!(err.to_string(), status_error(&server, reason, "heartbeat"));
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn a_server_that_cannot_be_reached_is_an_error() {
        common::install_crypto_provider();

        let err = heartbeat(&unreachable()).await.unwrap_err();
        assert!(is_connect_error(&err), "{err:#}");
    }
}

mod revision {
    use super::*;

    const TOKEN: &str = "the access token";

    /// A mock server that answers a request for the revision, with `TOKEN` as the bearer, with `response`, once.
    async fn revision_server(response: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/revision"))
            .and(header("authorization", format!("Bearer {TOKEN}")))
            .respond_with(response)
            .expect(1)
            .mount(&server).await;
        server
    }

    async fn revision_from(server: &MockServer) -> Result<u64, anyhow::Error> {
        revision(&server_url(server), &TOKEN.to_owned()).await
    }

    /// The server sends the revision as a JSON number.
    #[rstest]
    #[case::zero(0)]
    #[case::one(1)]
    #[case::large(1 << 53)]
    #[case::max(u64::MAX)]
    #[tokio::test]
    async fn is_the_number_the_server_sends(#[case] expected: u64) -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = revision_server(ResponseTemplate::new(200).set_body_string(expected.to_string())).await;

        assert_eq!(revision_from(&server).await?, expected);
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::unauthorized(401, "401 Unauthorized")]
    #[case::forbidden(403, "403 Forbidden")]
    #[case::not_found(404, "404 Not Found")]
    #[case::internal_server_error(500, "500 Internal Server Error")]
    #[case::service_unavailable(503, "503 Service Unavailable")]
    #[tokio::test]
    async fn an_error_status_is_an_error(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        // A number in the body isn't taken as the revision
        let server = revision_server(ResponseTemplate::new(status).set_body_string("7")).await;

        let err = revision_from(&server).await.unwrap_err();
        assert_eq!(err.to_string(), status_error(&server, reason, "revision"));
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason() -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = revision_server(refused(401, "This service token has expired")).await;

        let err = revision_from(&server).await.unwrap_err();
        assert_eq!(err.to_string(), "This service token has expired");
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::empty("")]
    #[case::negative("-1")]
    #[case::fraction("1.5")]
    #[case::too_large("18446744073709551616")]
    #[case::a_string("\"7\"")]
    #[case::null("null")]
    #[case::an_object("{\"revision\": 7}")]
    #[case::not_json("<html></html>")]
    #[tokio::test]
    async fn a_body_that_is_not_a_revision_is_an_error(#[case] body: &str) -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = revision_server(ResponseTemplate::new(200).set_body_string(body)).await;

        let err = revision_from(&server).await.unwrap_err();
        assert!(is_decode_error(&err), "{err:#}");
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn a_server_that_cannot_be_reached_is_an_error() {
        common::install_crypto_provider();

        let err = revision(&unreachable(), &TOKEN.to_owned()).await.unwrap_err();
        assert!(is_connect_error(&err), "{err:#}");
    }
}

mod signin {
    use super::*;

    fn email() -> Email {
        Email::new("someone@example.com").unwrap()
    }

    fn password() -> Password {
        Password::new("a password").unwrap()
    }

    fn session() -> LoginSession {
        LoginSession {
            access_token: "access".to_owned(),
            token_type: "bearer".to_owned(),
            expires_at: "2030-01-01T00:00:00Z".parse().unwrap(),
            refresh_token: "refresh".to_owned(),
            user: User {
                id: UserId(Uuid::from_u128(1)),
                email: email().to_string(),
                created_at: "2026-01-01T00:00:00Z".parse().unwrap(),
                ..User::default()
            },
        }
    }

    /// A mock server that answers a sign in with `email` and `password`, sent as JSON, with `response`, once.
    async fn signin_server(email: &Email, password: &Password, response: ResponseTemplate) -> MockServer {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .and(path("/api/v1/signin"))
            .and(body_json(json!({ "email": email.as_str(), "password": password.expose_secret() })))
            .respond_with(response)
            .expect(1)
            .mount(&server).await;
        server
    }

    #[tokio::test]
    async fn gives_the_session_the_server_sends_and_saves_nothing() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let server = signin_server(&email(), &password(), ResponseTemplate::new(200).set_body_json(session())).await;
        let url = server_url(&server);

        assert_eq!(signin(&url, &email(), &password()).await?, session());
        // There's no session to send yet
        assert_eq!(authorization_headers(&server).await, [None]);
        // Saving it is up to the caller
        assert_eq!(load_session(&url).await?, None);
        server.verify().await;
        Ok(())
    }

    /// The email and password go as they were typed, quotes, backslashes, spaces and all.
    #[tokio::test]
    async fn sends_the_email_and_password_as_they_are() -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let email = Email::new("Some.One+pvcs@Example.com")?;
        let password = Password::new(" p\"ä\\ss\n{}&= ")?;
        let server = signin_server(&email, &password, ResponseTemplate::new(200).set_body_json(session())).await;

        assert_eq!(signin(&server_url(&server), &email, &password).await?, session());
        server.verify().await;
        Ok(())
    }

    /// The server refuses a sign in with a reason (`server/src/auth/selfmanaged/signin.rs`), which the error gives.
    #[rstest]
    #[case::wrong_email_or_password("Incorrect Login")]
    #[case::unconfirmed("User must confirm email.")]
    #[tokio::test]
    async fn a_refusal_gives_the_servers_reason(#[case] reason: &str) -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = signin_server(&email(), &password(), refused(401, reason)).await;

        let err = signin(&server_url(&server), &email(), &password()).await.unwrap_err();
        assert_eq!(err.to_string(), reason);
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::unauthorized(401, "401 Unauthorized")]
    #[case::not_found(404, "404 Not Found")]
    #[case::internal_server_error(500, "500 Internal Server Error")]
    #[case::bad_gateway(502, "502 Bad Gateway")]
    #[tokio::test]
    async fn an_error_status_with_no_reason_names_the_status(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let response = ResponseTemplate::new(status).set_body_string("<html>Bad gateway</html>");
        let server = signin_server(&email(), &password(), response).await;

        let err = signin(&server_url(&server), &email(), &password()).await.unwrap_err();
        assert_eq!(err.to_string(), status_error(&server, reason, "signin"));
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::empty(ResponseTemplate::new(200))]
    #[case::not_a_session(ResponseTemplate::new(200).set_body_json(json!({ "message": "hello" })))]
    #[case::not_json(ResponseTemplate::new(200).set_body_string("<html></html>"))]
    #[tokio::test]
    async fn a_success_that_is_not_a_session_is_an_error(#[case] response: ResponseTemplate) -> Result<(), anyhow::Error> {
        common::install_crypto_provider();
        let server = signin_server(&email(), &password(), response).await;

        let err = signin(&server_url(&server), &email(), &password()).await.unwrap_err();
        assert!(is_decode_error(&err), "{err:#}");
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn a_server_that_cannot_be_reached_is_an_error() {
        common::install_crypto_provider();

        let err = signin(&unreachable(), &email(), &password()).await.unwrap_err();
        assert!(is_connect_error(&err), "{err:#}");
    }
}

mod find_users {
    use super::*;

    /// A session that needs no refresh, as `find_users` checks it against the real clock.
    fn fresh_session() -> LoginSession {
        LoginSession {
            access_token: "fresh access".to_owned(),
            expires_at: "2100-01-01T00:00:00Z".parse().unwrap(),
            refresh_token: "fresh refresh".to_owned(),
            ..LoginSession::default()
        }
    }

    fn user(id: u128, email: &str) -> User {
        User {
            id: UserId(Uuid::from_u128(id)),
            aud: "authenticated".to_owned(),
            email: email.to_owned(),
            confirmed_at: Some("2026-01-02T00:00:00Z".parse().unwrap()),
            last_sign_in_at: None,
            created_at: "2026-01-01T00:00:00Z".parse().unwrap(),
            updated_at: "2026-01-03T00:00:00Z".parse().unwrap(),
            ..User::default()
        }
    }

    fn users() -> Vec<User> {
        vec![user(1, "a@example.com"), user(2, "b@example.com")]
    }

    /// Mounts on `server` an answer, once, to a request for the users with `access_token` as the bearer.
    async fn answer_users(server: &MockServer, access_token: &str, response: ResponseTemplate) {
        Mock::given(method("GET"))
            .and(path("/api/v1/users"))
            .and(header("authorization", format!("Bearer {access_token}")))
            .respond_with(response)
            .expect(1)
            .mount(server).await;
    }

    /// A workspace on a mock server that answers a request for the users with `response`, signed in to it with
    /// `fresh_session`.
    async fn signed_in_workspace(response: ResponseTemplate) -> Result<(TestWorkspace, MockServer), anyhow::Error> {
        let server = MockServer::start().await;
        answer_users(&server, &fresh_session().access_token, response).await;
        let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
        ws.set_server_url(server_url(&server)).await?;
        save_session(&server_url(&server), &fresh_session()).await?;
        Ok((ws, server))
    }

    #[tokio::test]
    async fn gives_the_users_the_workspaces_server_sends() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (ws, server) = signed_in_workspace(ResponseTemplate::new(200).set_body_json(users())).await?;

        assert_eq!(find_users(&ws.dir).await?, users());
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn no_users_is_an_empty_list() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (ws, server) = signed_in_workspace(ResponseTemplate::new(200).set_body_json(json!([]))).await?;

        assert_eq!(find_users(&ws.dir).await?, []);
        server.verify().await;
        Ok(())
    }

    /// The server never sends a user's password hash, and the client doesn't need one.
    #[tokio::test]
    async fn users_come_without_their_passwords() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let mut sent = serde_json::to_value(users())?;
        sent[0]["encrypted_password"] = json!("a hash");
        let (ws, server) = signed_in_workspace(ResponseTemplate::new(200).set_body_json(sent)).await?;

        let found = find_users(&ws.dir).await?;
        assert_eq!(found, users());
        assert!(found.iter().all(|user| user.encrypted_password.is_empty()));
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn not_signed_in_is_an_error_and_sends_nothing() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let server = MockServer::start().await;
        let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
        ws.set_server_url(server_url(&server)).await?;
        // Signed in to another server only
        save_session(&unreachable(), &fresh_session()).await?;

        let err = find_users(&ws.dir).await.unwrap_err();
        assert_eq!(err.to_string(), format!("You are not signed in to {}", server.address()));
        assert!(server.received_requests().await.expect("requests are recorded").is_empty());
        Ok(())
    }

    /// A session about to expire is refreshed first, and the users asked for with the new access token.
    #[tokio::test]
    async fn a_session_about_to_expire_is_refreshed_first() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let server = MockServer::start().await;
        let expiring = LoginSession { expires_at: Timestamp::now(), ..fresh_session() };
        let refreshed = LoginSession { access_token: "new access".to_owned(), ..fresh_session() };
        Mock::given(method("POST"))
            .and(path("/api/v1/refresh"))
            .and(header("authorization", "Bearer fresh access"))
            .respond_with(ResponseTemplate::new(200).set_body_json(&refreshed))
            .expect(1)
            .mount(&server).await;
        answer_users(&server, "new access", ResponseTemplate::new(200).set_body_json(users())).await;
        let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
        ws.set_server_url(server_url(&server)).await?;
        save_session(&server_url(&server), &expiring).await?;

        assert_eq!(find_users(&ws.dir).await?, users());
        assert_eq!(load_session(&server_url(&server)).await?, Some(refreshed));
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::unauthorized(401, "client error (401 Unauthorized)")]
    #[case::forbidden(403, "client error (403 Forbidden)")]
    #[case::internal_server_error(500, "server error (500 Internal Server Error)")]
    #[case::service_unavailable(503, "server error (503 Service Unavailable)")]
    #[tokio::test]
    async fn an_error_status_is_an_error_and_keeps_the_session(#[case] status: u16, #[case] reason: &str) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (ws, server) = signed_in_workspace(ResponseTemplate::new(status).set_body_json(users())).await?;

        let err = find_users(&ws.dir).await.unwrap_err();
        assert_eq!(err.to_string(), status_error(&server, reason, "users"));
        // Only a refused refresh signs out
        assert_eq!(load_session(&server_url(&server)).await?, Some(fresh_session()));
        server.verify().await;
        Ok(())
    }

    #[rstest]
    #[case::empty(ResponseTemplate::new(200))]
    #[case::one_user(ResponseTemplate::new(200).set_body_json(user(1, "a@example.com")))]
    #[case::not_users(ResponseTemplate::new(200).set_body_json(json!([{ "email": "a@example.com" }])))]
    #[case::not_json(ResponseTemplate::new(200).set_body_string("<html></html>"))]
    #[tokio::test]
    async fn a_success_that_is_not_a_list_of_users_is_an_error(#[case] response: ResponseTemplate) -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let (ws, server) = signed_in_workspace(response).await?;

        let err = find_users(&ws.dir).await.unwrap_err();
        assert!(is_decode_error(&err), "{err:#}");
        server.verify().await;
        Ok(())
    }

    /// A folder that isn't a workspace has no server to ask.
    #[tokio::test]
    async fn a_folder_that_is_not_a_workspace_is_an_error() -> Result<(), anyhow::Error> {
        let _home = TestHome::install()?;
        let dir = tempfile::tempdir()?;

        find_users(dir.path()).await.unwrap_err();
        Ok(())
    }
}
