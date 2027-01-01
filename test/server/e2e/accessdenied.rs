//! What the server tells whoever's listening when it refuses someone who lacks a permission: who, what they tried and which
//! permissions it needs.

use std::sync::Arc;

use common::{
    auth::permission::PermissionType,
    client::{branch::{branch, delete_branch, rename_branch}, commit::edit_commit_message},
    db::{onetomany::branchparents::Parent, user::UserId},
    testing::Tree,
};
use enum_iterator::all;
use reqwest::{Method, StatusCode};
use serde_json::json;

use super::{events::{admin_id, assert_none, listening}, harness::{TestServer, commit_all, main_branch, write_tree}};
use crate::events::{details::accessdenied::AccessDenied, event::Event, eventdetails::EventDetails, operation::Operation};

/// Checks `events` is one refusal of `user_id`, for `operation`, which needs `permission_types`.
#[track_caller]
pub(super) fn assert_denied(events: &[Arc<Event>], user_id: UserId, operation: Operation, permission_types: &[PermissionType]) {
    let [event] = events else { panic!("Expected one event, got {events:?}") };
    assert_eq!(event.details, EventDetails::AccessDenied(AccessDenied { operation, permission_types: permission_types.to_vec(), count: 1 }));
    assert_eq!(event.user_id, Some(user_id));
    assert_eq!(event.revision, None);
}

#[tokio::test]
async fn a_request_without_the_permission_publishes_who_was_refused_and_what_it_needs() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    // Which none of these need
    let role = server.add_role("Nothing", &[PermissionType::BranchList]).await?;
    let nobody = server.add_user("nobody@example.com", role).await?;
    let admin = admin_id(&server).await?.to_string();
    let role = role.to_string();

    let user_query = format!("user_id={admin}");
    let user_role = format!("user_id={admin}&role_id={role}");
    let grant = format!("role_id={role}&permission_types[0]=RoleEdit");
    let rename = format!("role_id={role}&name=Everything");
    for (method, path, query, body, operation, permission_types) in [
        (Method::GET, vec!["users"], "", None, Operation::GetAllUsers, &[PermissionType::UserList][..]),
        (Method::PUT, vec!["users"], "", Some(json!({ "email": "new@example.com", "role_id": role })), Operation::CreateUser, &[PermissionType::UserCreate]),
        (Method::DELETE, vec!["users", &admin], "", None, Operation::DeleteUser, &[PermissionType::UserDelete]),
        (Method::PATCH, vec!["users", "role"], &user_role, None, Operation::SetUserRole, &[PermissionType::UserEditRole]),
        (Method::POST, vec!["invite", ""], &user_query, None, Operation::ResendInvite, &[PermissionType::UserCreate]),
        (Method::POST, vec!["passwordreset", ""], &user_query, None, Operation::SendPasswordReset, &[PermissionType::UserResetPassword]),
        (Method::POST, vec!["passwordreset", "force"], &user_query, None, Operation::ForcePasswordReset, &[PermissionType::UserResetPassword]),
        (Method::PUT, vec!["roles", ""], "name=Artist", None, Operation::CreateRole, &[PermissionType::RoleEdit]),
        (Method::PATCH, vec!["roles", ""], &grant, None, Operation::SetRolePermissions, &[PermissionType::RoleEdit]),
        (Method::PATCH, vec!["roles", "name"], &rename, None, Operation::RenameRole, &[PermissionType::RoleEdit]),
        (Method::DELETE, vec!["roles", &role], "", None, Operation::DeleteRole, &[PermissionType::RoleEdit]),
        (Method::GET, vec!["serviceusers"], "", None, Operation::GetAllServiceUsers, &[PermissionType::UserList]),
        (Method::POST, vec!["serviceusers"], "", Some(json!({ "name": "jenkins", "role_id": role })), Operation::CreateServiceUser, &[PermissionType::ServiceUserEdit]),
        (Method::PATCH, vec!["serviceusers", "role"], "", Some(json!({ "service_user_id": admin, "role_id": role })), Operation::SetServiceUserRole, &[PermissionType::ServiceUserEdit]),
        (Method::DELETE, vec!["serviceusers", &admin], "", None, Operation::DeleteServiceUser, &[PermissionType::ServiceUserEdit]),
        (Method::GET, vec!["servicetokens"], "", None, Operation::GetAllServiceTokens, &[PermissionType::ServiceUserEdit]),
        (Method::POST, vec!["servicetokens"], "", Some(json!({ "service_user_id": admin, "name": "nightly", "expires_at": null })), Operation::CreateServiceToken, &[PermissionType::ServiceUserEdit]),
        (Method::DELETE, vec!["servicetokens", &admin], "", None, Operation::RevokeServiceToken, &[PermissionType::ServiceUserEdit]),
        (Method::POST, vec!["sync"], "", Some(json!({ "since_revision": 0 })), Operation::SyncDb, &[PermissionType::DbSync]),
        (Method::GET, vec!["events"], "", None, Operation::StreamEvents, &[PermissionType::EventStream]),
        (Method::GET, vec!["webhooks"], "", None, Operation::GetAllWebhooks, &[PermissionType::WebhookList]),
        (Method::GET, vec!["lockrules"], "", None, Operation::ListLockRules, &[PermissionType::LockRuleList]),
    ] {
        let (response, events) = listening(&server, server.send_query(&nobody.url, method.clone(), &path, query, body)).await;
        let (status, text) = response?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path:?} {query}: {text}");
        assert_denied(&events, nobody.user_id, operation, permission_types);
    }
    Ok(())
}

/// Lock rules are made, changed and deleted with the one permission, so trying each is trying the same thing again.
#[tokio::test]
async fn trying_again_is_not_published_at_once() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let ws = server.workspace("ws").await?;
    let main = main_branch(&ws).await?;
    let lock_rule_id = server.add_lock_rule("*.png", &[main]).await?;
    let dev = server.add_developer("dev@example.com").await?;

    let body = json!({ "patterns": ["*.jpg"], "destinations": [main], "excluded_branches": [] });
    let (response, events) = listening(&server, server.send_json(&dev.url, Method::POST, &["lockrules"], Some(body.clone()))).await;
    assert_eq!(response?.0, StatusCode::FORBIDDEN);
    assert_denied(&events, dev.user_id, Operation::EditLockRules, &[PermissionType::LockRuleEdit]);

    let change = json!({ "lock_rule_id": lock_rule_id, "pattern": "*.jpg", "destinations": [main], "excluded_branches": [] });
    for (method, path, body) in [
        (Method::POST, vec!["lockrules"], Some(body)),
        (Method::PATCH, vec!["lockrules"], Some(change)),
        (Method::DELETE, vec!["lockrules", &lock_rule_id.to_string()], None),
    ] {
        let (response, events) = listening(&server, server.send_json(&dev.url, method.clone(), &path, body)).await;
        assert_eq!(response?.0, StatusCode::FORBIDDEN, "{method}");
        assert_none(&events);
    }
    Ok(())
}

/// For their own, the permission for only their own would have done.
#[tokio::test]
async fn whose_it_is_decides_the_permission_it_needs() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let admins = server.workspace("admins").await?;
    let main = main_branch(&admins).await?;
    write_tree(&admins, &Tree::new().file("readme.txt", "Read me"))?;
    let base = commit_all(&admins, "Base").await?;
    let fix = branch(&Parent::Branch(main), "fix", &admins).await?;
    let role = server.add_role("Brancher", &[PermissionType::DbSync, PermissionType::BlobDownload, PermissionType::BranchCreate, PermissionType::BranchEditOwn]).await?;
    let brancher = server.add_user("brancher@example.com", role).await?;
    let theirs = server.workspace_at(&brancher.url, "theirs").await?;
    let own = branch(&Parent::Branch(main), "own", &theirs).await?;

    let (renamed, events) = listening(&server, rename_branch(&fix, "theirs", &theirs)).await;
    renamed.expect_err("Renamed the admin's branch");
    assert_denied(&events, brancher.user_id, Operation::RenameBranch, &[PermissionType::BranchEdit]);
    let (deleted, events) = listening(&server, delete_branch(&fix, &theirs)).await;
    deleted.expect_err("Deleted the admin's branch");
    assert_denied(&events, brancher.user_id, Operation::DeleteBranch, &[PermissionType::BranchDelete]);
    let (edited, events) = listening(&server, edit_commit_message(&base, "Edited", &theirs)).await;
    edited.expect_err("Edited the admin's commit");
    assert_denied(&events, brancher.user_id, Operation::EditCommitMessage, &[PermissionType::CommitEdit]);

    let (response, events) = listening(&server, server.send_json(&brancher.url, Method::DELETE, &["commit", &base.to_string()], None)).await;
    assert_eq!(response?.0, StatusCode::FORBIDDEN);
    assert_denied(&events, brancher.user_id, Operation::DeleteCommit, &[PermissionType::CommitDelete]);

    let (deleted, events) = listening(&server, delete_branch(&own, &theirs)).await;
    deleted.expect_err("Deleted their own branch without the permission");
    assert_denied(&events, brancher.user_id, Operation::DeleteBranch, &[PermissionType::BranchDeleteOwn]);
    Ok(())
}

/// Someone who can edit users still can't touch those who can do more than they can.
#[tokio::test]
async fn being_outranked_publishes_the_permissions_they_would_need() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let role = server.add_role("Helpdesk", &[PermissionType::UserEditRole, PermissionType::UserResetPassword]).await?;
    let helpdesk = server.add_user("helpdesk@example.com", role).await?;
    let admin = admin_id(&server).await?;
    let everything = all::<PermissionType>().collect::<Vec<_>>();

    let reset = format!("user_id={admin}");
    let demote = format!("user_id={admin}&role_id={role}");
    for (method, path, query, operation) in [
        (Method::POST, vec!["passwordreset", ""], &reset, Operation::SendPasswordReset),
        (Method::POST, vec!["passwordreset", "force"], &reset, Operation::ForcePasswordReset),
        (Method::PATCH, vec!["users", "role"], &demote, Operation::SetUserRole),
    ] {
        let (response, events) = listening(&server, server.send_query(&helpdesk.url, method, &path, query, None)).await;
        let (status, text) = response?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{path:?}: {text}");
        assert_denied(&events, helpdesk.user_id, operation, &everything);
    }
    Ok(())
}
