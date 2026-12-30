//! What the server tells whoever's listening about users and roles: one event for each change, with who did it and to
//! whom, and none for one it refuses or that changes nothing. They aren't in the repository, so they have no revision.

use std::sync::Arc;

use anyhow::Context;
use common::{
    auth::{invite::Invite, passwordreset::PasswordReset, permission::PermissionType, role::{Role, RoleId}},
    db::user::UserId,
};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};

use super::{events::{admin_id, assert_none, listening}, harness::{ADMIN_EMAIL, ADMIN_PASSWORD, TestServer}};
use crate::events::{
    details::{
        rolecreated::RoleCreated,
        roledeleted::RoleDeleted,
        rolepermissionschanged::RolePermissionsChanged,
        rolerenamed::RoleRenamed,
        userdeleted::UserDeleted,
        userinvited::UserInvited,
        userjoined::UserJoined,
        userpasswordreset::UserPasswordReset,
        userrolechanged::UserRoleChanged,
    },
    event::Event,
    eventdetails::EventDetails,
    eventrole::EventRole,
    userpasswordresetcause::UserPasswordResetCause,
};

const PASSWORD: &str = "Copper-Meadow-Signal-3058";
const NEW_PASSWORD: &str = "Amber-Glacier-Violin-6142";

/// Checks `events` is one event, by `user_id`, with no revision and with `details`.
#[track_caller]
fn assert_only(events: &[Arc<Event>], user_id: UserId, details: EventDetails) {
    let [event] = events else { panic!("Expected one event, got {events:?}") };
    assert_eq!(event.details, details);
    assert_eq!(event.user_id, Some(user_id));
    assert_eq!(event.revision, None);
}

fn developer() -> EventRole {
    EventRole { id: RoleId::DEVELOPER, name: "developer".to_owned() }
}

fn event_role(id: RoleId, name: &str) -> EventRole {
    EventRole { id, name: name.to_owned() }
}

fn password_reset(cause: UserPasswordResetCause, target_user_id: UserId) -> EventDetails {
    EventDetails::UserPasswordReset(UserPasswordReset { cause, target_user_id })
}

async fn invite(server: &TestServer, email: &str) -> Result<Invite, anyhow::Error> {
    server.call(&server.url, Method::PUT, &["users"], "", Some(json!({ "email": email, "role_id": RoleId::DEVELOPER }))).await
}

/// What's posted to set `password` through `link`, an invite or a password reset.
fn accept(link: Option<&str>, password: &str) -> Result<Option<Value>, anyhow::Error> {
    let token = link.and_then(|link| link.rsplit('/').next()).context("The server gave no link, though it has no mailer")?;
    Ok(Some(json!({ "token": token, "password": password })))
}

#[tokio::test]
async fn an_invited_user_publishes_who_invited_them_and_when_they_join() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;

    let (invited, events) = listening(&server, invite(&server, "dev@example.com")).await;
    let invited = invited?;
    let user_id = invited.user.id;
    assert_only(&events, admin, EventDetails::UserInvited(UserInvited { target_user_id: user_id, role: developer() }));

    // Sent again, it's the same invitation
    let (resent, events) = listening(&server, server.call::<Invite>(&server.url, Method::POST, &["invite", ""], &format!("user_id={user_id}"), None)).await;
    let resent = resent?;
    assert_none(&events);

    let path = ["invite", "accept"];
    let (refused, events) = listening(&server, server.send_json(&server.url, Method::POST, &path, accept(resent.delivery.unsent_link(), "weak")?)).await;
    assert_eq!(refused?.0, StatusCode::BAD_REQUEST);
    assert_none(&events);

    // They did it, not the admin whose session the request has
    let (joined, events) = listening(&server, server.call::<Value>(&server.url, Method::POST, &path, "", accept(resent.delivery.unsent_link(), PASSWORD)?)).await;
    joined?;
    assert_only(&events, user_id, EventDetails::UserJoined(UserJoined { target_user_id: user_id }));
    Ok(())
}

#[tokio::test]
async fn a_password_reset_is_published_once_the_old_password_stops_working() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let user_id = server.add_developer("dev@example.com").await?.user_id;
    let query = format!("user_id={user_id}");

    // Sending a link changes nothing until it's used
    let (sent, events) = listening(&server, server.call::<PasswordReset>(&server.url, Method::POST, &["passwordreset", ""], &query, None)).await;
    let sent = sent?;
    assert_none(&events);
    let body = accept(sent.delivery.unsent_link(), PASSWORD)?;
    let (reset, events) = listening(&server, server.call::<Value>(&server.url, Method::POST, &["passwordreset", "accept"], "", body.clone())).await;
    reset?;
    assert_only(&events, user_id, password_reset(UserPasswordResetCause::LinkUsed, user_id));

    // A link only works once
    let (refused, events) = listening(&server, server.send_json(&server.url, Method::POST, &["passwordreset", "accept"], body)).await;
    assert_eq!(refused?.0, StatusCode::NOT_FOUND);
    assert_none(&events);

    // Forced, they're locked out at once, and accept an invite again, though they joined before
    let (forced, events) = listening(&server, server.call::<Invite>(&server.url, Method::POST, &["passwordreset", "force"], &query, None)).await;
    let forced = forced?;
    assert_only(&events, admin, password_reset(UserPasswordResetCause::Forced, user_id));
    let body = accept(forced.delivery.unsent_link(), NEW_PASSWORD)?;
    let (accepted, events) = listening(&server, server.call::<Value>(&server.url, Method::POST, &["invite", "accept"], "", body)).await;
    accepted?;
    assert_only(&events, user_id, password_reset(UserPasswordResetCause::LinkUsed, user_id));
    Ok(())
}

/// Someone who knows their password and changes it hasn't reset it.
#[tokio::test]
async fn changing_your_own_password_is_not_a_reset() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let body = json!({ "current_password": ADMIN_PASSWORD, "new_password": NEW_PASSWORD });
    let (changed, events) = listening(&server, server.call::<Value>(&server.url, Method::POST, &["password", "change"], "", Some(body))).await;
    changed?;
    assert_none(&events);
    Ok(())
}

#[tokio::test]
async fn a_changed_role_and_a_deleted_user_publish_the_role_they_had() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?;
    let user_id = server.add_developer("dev@example.com").await?.user_id;
    let artist = server.add_role("Artist", &[PermissionType::BranchList]).await?;
    let query = format!("user_id={user_id}&role_id={artist}");

    let (changed, events) = listening(&server, server.call::<Role>(&server.url, Method::PATCH, &["users", "role"], &query, None)).await;
    changed?;
    assert_only(&events, admin, EventDetails::UserRoleChanged(UserRoleChanged { target_user_id: user_id, role: event_role(artist, "Artist"), old_role: developer() }));

    // To the role they have
    let (unchanged, events) = listening(&server, server.call::<Role>(&server.url, Method::PATCH, &["users", "role"], &query, None)).await;
    unchanged?;
    assert_none(&events);

    let path = ["users", &user_id.to_string()];
    let (deleted, events) = listening(&server, server.call::<Value>(&server.url, Method::DELETE, &path, "", None)).await;
    deleted?;
    assert_only(&events, admin, EventDetails::UserDeleted(UserDeleted { target_user_id: user_id, role: event_role(artist, "Artist") }));

    let (refused, events) = listening(&server, server.send(Method::DELETE, &path)).await;
    assert_eq!(refused?.0, StatusCode::NOT_FOUND);
    assert_none(&events);
    Ok(())
}

/// Someone other than the admin does it, so who did it isn't just whoever set up the server.
#[tokio::test]
async fn each_role_change_publishes_what_the_role_was() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let keeper_role = server.add_role("Keeper", &[PermissionType::RoleEdit]).await?;
    let keeper = server.add_user("keeper@example.com", keeper_role).await?;

    let (created, events) = listening(&server, server.call::<Role>(&keeper.url, Method::PUT, &["roles", ""], "name=Artist", None)).await;
    let id = created?.id;
    assert_only(&events, keeper.user_id, EventDetails::RoleCreated(RoleCreated { role: event_role(id, "Artist") }));

    // In the order permissions are listed in, whatever order they're sent in
    let changed_to = |permission_types: &[PermissionType], old_permission_types: &[PermissionType]| EventDetails::RolePermissionsChanged(RolePermissionsChanged {
        role: event_role(id, "Artist"),
        permission_types: permission_types.to_vec(),
        old_permission_types: old_permission_types.to_vec(),
    });
    let query = format!("role_id={id}&permission_types[0]=LockCreate&permission_types[1]=CommitList&permission_types[2]=BranchList");
    let (changed, events) = listening(&server, server.call::<Value>(&keeper.url, Method::PATCH, &["roles", ""], &query, None)).await;
    changed?;
    let first = [PermissionType::BranchList, PermissionType::CommitList, PermissionType::LockCreate];
    assert_only(&events, keeper.user_id, changed_to(&first, &[]));
    let query = format!("role_id={id}&permission_types[0]=UserList");
    let (changed, events) = listening(&server, server.call::<Value>(&keeper.url, Method::PATCH, &["roles", ""], &query, None)).await;
    changed?;
    assert_only(&events, keeper.user_id, changed_to(&[PermissionType::UserList], &first));

    let query = format!("role_id={id}&name=Painter");
    let (renamed, events) = listening(&server, server.call::<Role>(&keeper.url, Method::PATCH, &["roles", "name"], &query, None)).await;
    renamed?;
    assert_only(&events, keeper.user_id, EventDetails::RoleRenamed(RoleRenamed { role: event_role(id, "Painter"), old_name: "Artist".to_owned() }));

    let (deleted, events) = listening(&server, server.call::<Value>(&keeper.url, Method::DELETE, &["roles", &id.to_string()], "", None)).await;
    deleted?;
    assert_only(&events, keeper.user_id, EventDetails::RoleDeleted(RoleDeleted { role: event_role(id, "Painter") }));
    Ok(())
}

#[tokio::test]
async fn a_refused_user_or_role_change_publishes_nothing() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admin = admin_id(&server).await?.to_string();
    let dev = server.add_developer("dev@example.com").await?;
    let dev_id = dev.user_id.to_string();
    let developer = RoleId::DEVELOPER.to_string();
    let admin_role = RoleId::ADMIN.to_string();
    let new_user = |email: &str| Some(json!({ "email": email, "role_id": RoleId::DEVELOPER }));

    let to_developer = format!("user_id={admin}&role_id={developer}");
    let to_admin = format!("user_id={dev_id}&role_id={admin_role}");
    let force_admin = format!("user_id={admin}");
    let rename_developer = format!("role_id={developer}&name=admin");
    let rename_admin = format!("role_id={admin_role}&name=owner");
    let grant = format!("role_id={developer}&permission_types[0]=RoleEdit");
    let grant_admin = format!("role_id={admin_role}&permission_types[0]=RoleEdit");
    for (url, method, path, query, body, expected) in [
        // By someone who can't
        (&dev.url, Method::PUT, vec!["users"], "", new_user("new@example.com"), StatusCode::FORBIDDEN),
        (&dev.url, Method::DELETE, vec!["users", &admin], "", None, StatusCode::FORBIDDEN),
        (&dev.url, Method::PATCH, vec!["users", "role"], &to_admin, None, StatusCode::FORBIDDEN),
        (&dev.url, Method::POST, vec!["passwordreset", "force"], &force_admin, None, StatusCode::FORBIDDEN),
        (&dev.url, Method::PUT, vec!["roles", ""], "name=Artist", None, StatusCode::FORBIDDEN),
        (&dev.url, Method::PATCH, vec!["roles", ""], &grant, None, StatusCode::FORBIDDEN),
        (&dev.url, Method::PATCH, vec!["roles", "name"], &rename_developer, None, StatusCode::FORBIDDEN),
        (&dev.url, Method::DELETE, vec!["roles", &developer], "", None, StatusCode::FORBIDDEN),
        // To themself
        (&server.url, Method::DELETE, vec!["users", &admin], "", None, StatusCode::BAD_REQUEST),
        (&server.url, Method::PATCH, vec!["users", "role"], &to_developer, None, StatusCode::BAD_REQUEST),
        (&server.url, Method::POST, vec!["passwordreset", "force"], &force_admin, None, StatusCode::BAD_REQUEST),
        // Someone who's already a user, and a name that's taken
        (&server.url, Method::PUT, vec!["users"], "", new_user(ADMIN_EMAIL), StatusCode::CONFLICT),
        (&server.url, Method::PUT, vec!["roles", ""], "name=developer", None, StatusCode::CONFLICT),
        (&server.url, Method::PATCH, vec!["roles", "name"], &rename_developer, None, StatusCode::CONFLICT),
        // The admin role, and one that someone has
        (&server.url, Method::PATCH, vec!["roles", "name"], &rename_admin, None, StatusCode::BAD_REQUEST),
        (&server.url, Method::PATCH, vec!["roles", ""], &grant_admin, None, StatusCode::BAD_REQUEST),
        (&server.url, Method::DELETE, vec!["roles", &admin_role], "", None, StatusCode::BAD_REQUEST),
        (&server.url, Method::DELETE, vec!["roles", &developer], "", None, StatusCode::CONFLICT),
    ] {
        let (response, events) = listening(&server, server.send_query(url, method.clone(), &path, query, body)).await;
        let (status, text) = response?;
        assert_eq!(status, expected, "{method} {path:?} {query}: {text}");
        assert_none(&events);
    }
    Ok(())
}
