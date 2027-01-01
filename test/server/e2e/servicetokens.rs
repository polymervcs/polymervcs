//! Using the server with a service token, as a CI system would: it acts as its service user, with the role that has, and
//! can't do what's only for people who sign in.

use common::{
    auth::{caller::Caller, createdservicetoken::CreatedServiceToken, permission::PermissionType, role::{Role, RoleId}, servicetoken::ServiceToken, serviceuser::ServiceUser},
    client::{
        bearertoken::use_service_token,
        findusers::find_user_names,
        sessionstore::{delete_session, load_session},
        switch::{switch, switch_to_branch_name},
        workspace::create_workspace,
    },
    db::{commit::CommitId, onetomany::branchparents::Parent},
    get_workspace, open_workspace_db,
    testing::{Tree, workspace::disk_tree},
};
use futures_util::future::try_join_all;
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use super::{accessdenied::assert_denied, authevents::assert_only, events::{admin_id, assert_none, listening}, harness::{ADMIN_EMAIL, TestServer, commit_all, send, working_parent, write_tree}};
use crate::events::{
    details::{
        rolecreated::RoleCreated,
        servicetokencreated::ServiceTokenCreated,
        servicetokenrevoked::ServiceTokenRevoked,
        serviceusercreated::ServiceUserCreated,
        serviceuserdeleted::ServiceUserDeleted,
        serviceuserrolechanged::ServiceUserRoleChanged,
    },
    eventdetails::EventDetails,
    eventrole::EventRole,
    operation::Operation,
};

/// Makes a service user named jenkins with the role `role_id`, and a token for it, as the admin does on the server's web page.
pub(super) async fn jenkins(server: &TestServer, role_id: RoleId) -> Result<(ServiceUser, CreatedServiceToken), anyhow::Error> {
    let service_user: ServiceUser = server.call(&server.url, Method::POST, &["serviceusers"], "", Some(json!({ "name": "jenkins", "role_id": role_id }))).await?;
    let created = make_token(server, &service_user).await?;
    Ok((service_user, created))
}

async fn make_token(server: &TestServer, service_user: &ServiceUser) -> Result<CreatedServiceToken, anyhow::Error> {
    server.call(&server.url, Method::POST, &["servicetokens"], "", Some(json!({ "service_user_id": service_user.id, "name": "nightly", "expires_at": null }))).await
}

async fn send_with(server: &TestServer, token: &CreatedServiceToken, method: Method, path: &[&str], query: &str, body: Option<Value>) -> Result<(StatusCode, String), anyhow::Error> {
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

#[tokio::test]
async fn each_change_to_a_service_user_or_its_tokens_is_published() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let ci = server.add_role("CI", &[PermissionType::CommitList]).await?;
    let ci_role = EventRole { id: ci, name: "CI".to_owned() };
    let developer = EventRole { id: RoleId::DEVELOPER, name: "developer".to_owned() };

    let body = json!({ "name": "jenkins", "role_id": RoleId::DEVELOPER });
    let (created, events) = listening(&server, server.call::<ServiceUser>(&server.url, Method::POST, &["serviceusers"], "", Some(body.clone()))).await;
    let jenkins = created?;
    assert_only(&events, admin, EventDetails::ServiceUserCreated(ServiceUserCreated { service_user: jenkins.clone().into(), role: developer.clone() }));
    let (refused, events) = listening(&server, server.send_json(&server.url, Method::POST, &["serviceusers"], Some(body))).await;
    assert_eq!(refused?.0, StatusCode::CONFLICT);
    assert_none(&events);

    let body = json!({ "service_user_id": jenkins.id, "role_id": ci });
    let (moved, events) = listening(&server, server.call::<ServiceUser>(&server.url, Method::PATCH, &["serviceusers", "role"], "", Some(body.clone()))).await;
    assert_eq!(moved?.role_id, ci);
    assert_only(&events, admin, EventDetails::ServiceUserRoleChanged(ServiceUserRoleChanged { service_user: jenkins.clone().into(), role: ci_role.clone(), old_role: developer }));
    // To the role it has
    let (unchanged, events) = listening(&server, server.call::<ServiceUser>(&server.url, Method::PATCH, &["serviceusers", "role"], "", Some(body))).await;
    unchanged?;
    assert_none(&events);

    let (made, events) = listening(&server, make_token(&server, &jenkins)).await;
    let made = made?;
    assert_only(&events, admin, EventDetails::ServiceTokenCreated(ServiceTokenCreated { service_token: made.service_token.clone().into(), service_user: jenkins.clone().into(), expires_at: None }));

    let path = ["servicetokens", &made.service_token.id.to_string()];
    let (revoked, events) = listening(&server, server.call::<Value>(&server.url, Method::DELETE, &path, "", None)).await;
    revoked?;
    assert_only(&events, admin, EventDetails::ServiceTokenRevoked(ServiceTokenRevoked { service_token: made.service_token.into(), service_user: jenkins.clone().into() }));
    let (refused, events) = listening(&server, server.send(Method::DELETE, &path)).await;
    assert_eq!(refused?.0, StatusCode::NOT_FOUND);
    assert_none(&events);

    // Its tokens go with it, with no event of their own
    make_token(&server, &jenkins).await?;
    let path = ["serviceusers", &jenkins.id.to_string()];
    let (deleted, events) = listening(&server, server.call::<Value>(&server.url, Method::DELETE, &path, "", None)).await;
    deleted?;
    assert_only(&events, admin, EventDetails::ServiceUserDeleted(ServiceUserDeleted { service_user: jenkins.into(), role: ci_role }));
    Ok(())
}

#[tokio::test]
async fn a_revoked_token_stops_working_and_the_others_do_not() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let (jenkins, revoked) = jenkins(&server, RoleId::DEVELOPER).await?;
    let kept = make_token(&server, &jenkins).await?;

    let (_, listed) = server.send(Method::GET, &["servicetokens"]).await?;
    assert!(!listed.contains(revoked.expose_secret()), "The list has the token itself");
    server.call::<Value>(&server.url, Method::DELETE, &["servicetokens", &revoked.service_token.id.to_string()], "", None).await?;

    assert_eq!(send_with(&server, &revoked, Method::GET, &["users"], "", None).await?.0, StatusCode::UNAUTHORIZED);
    assert_eq!(send_with(&server, &kept, Method::GET, &["users"], "", None).await?.0, StatusCode::OK);
    let listed: Vec<ServiceToken> = server.call(&server.url, Method::GET, &["servicetokens"], "", None).await?;
    assert_eq!(listed.iter().map(|service_token| service_token.id).collect::<Vec<_>>(), [kept.service_token.id]);
    assert!(listed[0].last_used_at.is_some());
    Ok(())
}

/// As a developer, who can't change service users, but sees their commits and locks.
#[tokio::test]
async fn clients_find_the_names_of_service_users() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let (jenkins, _) = jenkins(&server, RoleId::DEVELOPER).await?;
    let dev = server.add_developer("dev@example.com").await?;
    let theirs = server.workspace_at(&dev.url, "theirs").await?;

    let expected = [(admin, ADMIN_EMAIL), (dev.user_id, "dev@example.com"), (jenkins.id, "jenkins")];
    assert_eq!(find_user_names(&theirs).await?, expected.map(|(id, name)| (id, name.to_owned())).into());
    Ok(())
}

#[tokio::test]
async fn anyone_can_ask_who_their_token_is_for() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let role_id = server.add_role("CI", &[PermissionType::CommitList]).await?;
    let (jenkins, token) = jenkins(&server, role_id).await?;

    let admin: Caller = server.call(&server.url, Method::GET, &["caller"], "", None).await?;
    assert_eq!(admin, Caller { id: admin_id(&server).await?, name: ADMIN_EMAIL.to_owned() });
    let (status, caller) = send_with(&server, &token, Method::GET, &["caller"], "", None).await?;
    assert_eq!(status, StatusCode::OK, "{caller}");
    assert_eq!(serde_json::from_str::<Caller>(&caller)?, Caller { id: jenkins.id, name: "jenkins".to_owned() });
    Ok(())
}

/// As a CI job does: no one is signed in, and it's told which commit to build.
#[tokio::test]
async fn a_client_with_a_token_makes_a_workspace_and_switches_to_a_commit() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let (first, second) = (Tree::new().file("a.txt", "one"), Tree::new().file("a.txt", "two").file("b.txt", "b"));
    write_tree(&ws, &first)?;
    let first_commit = commit_all(&ws, "First").await?;
    write_tree(&ws, &second)?;
    let second_commit = commit_all(&ws, "Second").await?;
    let role_id = server.add_role("CI", &[PermissionType::DbSync, PermissionType::BlobDownload]).await?;
    let (jenkins, token) = jenkins(&server, role_id).await?;

    delete_session(&server.url).await?;
    use_service_token(&format!("{}\n", token.expose_secret()))?;

    let job = server.workspace("job").await?;
    assert_eq!(get_workspace(&mut open_workspace_db(&job).await?).await?.user_id, jenkins.id);
    assert_eq!(disk_tree(&job)?, second);

    switch(&Parent::Commit(first_commit), &job).await?;
    assert_eq!(disk_tree(&job)?, first);
    assert_eq!(working_parent(&job).await?, Parent::Commit(first_commit));

    let err = switch(&Parent::Commit(CommitId(99)), &job).await.unwrap_err();
    assert_eq!(err.to_string(), "Commit 99 not found");
    assert_eq!(disk_tree(&job)?, first);

    switch_to_branch_name("main", &job).await?;
    assert_eq!(disk_tree(&job)?, second);
    assert_eq!(working_parent(&job).await?, Parent::Commit(second_commit));

    // Its role can't commit
    write_tree(&job, &Tree::new().file("c.txt", "c"))?;
    commit_all(&job, "Third").await.unwrap_err();
    Ok(())
}

#[tokio::test]
async fn what_a_client_with_a_token_commits_is_its_service_users() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let (jenkins, token) = jenkins(&server, RoleId::DEVELOPER).await?;
    delete_session(&server.url).await?;
    use_service_token(token.expose_secret())?;

    let job = server.workspace("job").await?;
    write_tree(&job, &Tree::new().file("a.txt", "a"))?;
    let commit_id = commit_all(&job, "Bump the version").await?;
    assert_eq!(server.commit(commit_id).await?.user_id, jenkins.id);
    Ok(())
}

#[tokio::test]
async fn a_client_whose_token_is_revoked_is_told_so() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let (_, token) = jenkins(&server, RoleId::DEVELOPER).await?;
    use_service_token(token.expose_secret())?;
    let job = server.workspace("job").await?;
    server.call::<Value>(&server.url, Method::DELETE, &["servicetokens", &token.service_token.id.to_string()], "", None).await?;

    let err = switch_to_branch_name("main", &job).await.unwrap_err();
    assert_eq!(err.to_string(), "This service token is not valid");

    // Nothing is left of a workspace that couldn't be made
    let folder = tempfile::tempdir()?;
    let err = create_workspace(&server.url, &"job".to_owned(), folder.path()).await.unwrap_err();
    assert_eq!(err.to_string(), "This service token is not valid");
    assert!(!folder.path().join("job").exists());
    Ok(())
}
