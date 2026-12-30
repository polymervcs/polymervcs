//! Using the server with a service token, as a CI system would: it acts as its service user, with the role that has, and
//! can't do what's only for people who sign in.

use common::{
    auth::{permission::PermissionType, role::{Role, RoleId}, serviceuser::ServiceUser, validation::servicename::ServiceName},
    client::sessionstore::load_session,
    testing::Tree,
};
use futures_util::future::try_join_all;
use reqwest::{Method, StatusCode};
use secrecy::{ExposeSecret, SecretString};
use serde_json::{Value, json};

use super::{accessdenied::assert_denied, events::listening, harness::{TestServer, commit_all, send, write_tree}};
use crate::{auth::Auth, events::{details::rolecreated::RoleCreated, eventdetails::EventDetails, eventrole::EventRole, operation::Operation}};

/// Makes a service user named jenkins with the role `role_id`, and a token for it, as the admin.
async fn jenkins(server: &TestServer, role_id: RoleId) -> Result<(ServiceUser, SecretString), anyhow::Error> {
    let admin = load_session(&server.url).await?.unwrap().user;
    let Auth::SelfManaged(auth) = &*server.auth;
    let service_user = auth.create_service_user(admin.clone().into(), ServiceName::try_new("jenkins")?, role_id).await?;
    let (_, token) = auth.create_service_token(admin, service_user.id, ServiceName::try_new("nightly")?, None).await?;
    Ok((service_user, token))
}

async fn send_with(server: &TestServer, token: &SecretString, method: Method, path: &[&str], query: &str, body: Option<Value>) -> Result<(StatusCode, String), anyhow::Error> {
    send(&server.url, Some(token.expose_secret()), method, path, query, body).await
}

#[tokio::test]
async fn a_token_does_what_its_service_users_role_allows() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &Tree::new().file("readme.txt", "Read me"))?;
    let commit_id = commit_all(&ws, "Add the readme").await?;
    let role_id = server.add_role("CI", &[PermissionType::CommitList, PermissionType::RoleEdit]).await?;
    let (jenkins, token) = jenkins(&server, role_id).await?;

    let (status, files) = send_with(&server, &token, Method::GET, &["commit", &commit_id.to_string(), "files"], "", None).await?;
    assert_eq!(status, StatusCode::OK, "{files}");
    assert!(files.contains("readme.txt"), "{files}");

    // Events name it as they do anyone
    let (created, events) = listening(&server, send_with(&server, &token, Method::PUT, &["roles", ""], "name=Artist", None)).await;
    let (status, created) = created?;
    assert_eq!(status, StatusCode::OK, "{created}");
    let role: Role = serde_json::from_str(&created)?;
    let [event] = &events[..] else { panic!("Expected one event, got {events:?}") };
    assert_eq!(event.user_id, Some(jenkins.id));
    assert_eq!(event.details, EventDetails::RoleCreated(RoleCreated { role: EventRole { id: role.id, name: "Artist".to_owned() } }));

    let (refused, events) = listening(&server, send_with(&server, &token, Method::GET, &["users"], "", None)).await;
    assert_eq!(refused?.0, StatusCode::FORBIDDEN);
    assert_denied(&events, jenkins.id, Operation::GetAllUsers, &[PermissionType::UserList]);
    Ok(())
}

/// Refresh tokens, which jobs can't share, are why there are service tokens. The first use of a token also saves when it
/// was used, which these all try to at once.
#[tokio::test]
async fn jobs_can_use_a_token_at_once() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let (_, token) = jenkins(&server, RoleId::DEVELOPER).await?;
    for (status, text) in try_join_all((0..16).map(|_| send_with(&server, &token, Method::GET, &["users"], "", None))).await? {
        assert_eq!(status, StatusCode::OK, "{text}");
    }
    Ok(())
}

#[tokio::test]
async fn a_token_cannot_sign_in_refresh_or_change_a_password() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let (_, token) = jenkins(&server, RoleId::ADMIN).await?;
    let secret = token.expose_secret();
    let refresh_token = load_session(&server.url).await?.unwrap().refresh_token;

    for (path, body, expected) in [
        (&["signin"][..], json!({ "email": "jenkins", "password": secret }), StatusCode::UNAUTHORIZED),
        (&["signin"], json!({ "email": "", "password": "" }), StatusCode::UNAUTHORIZED),
        (&["refresh"], json!({ "refresh_token": secret }), StatusCode::UNAUTHORIZED),
        // With someone else's
        (&["refresh"], json!({ "refresh_token": refresh_token }), StatusCode::BAD_REQUEST),
        (&["password", "change"], json!({ "current_password": "", "new_password": "Amber-Glacier-Violin-6142" }), StatusCode::FORBIDDEN),
        (&["signout"], json!({}), StatusCode::BAD_REQUEST),
    ] {
        let (status, text) = send_with(&server, &token, Method::POST, path, "", Some(body)).await?;
        assert_eq!(status, expected, "{path:?}: {text}");
    }
    assert_eq!(send_with(&server, &token, Method::GET, &["users"], "", None).await?.0, StatusCode::OK);
    Ok(())
}
