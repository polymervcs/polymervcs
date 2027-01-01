//! Making service users and their tokens, who may, and which tokens are accepted.

use std::time::Duration;

use common::auth::{caller::Caller, role::{ROLE_DEVELOPER_DEFAULT_PERMISSIONS, RoleId}};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};
use tempfile::TempDir;
use url::Url;

use super::*;
use crate::events::events::Events;

const EMAIL: &str = "admin@example.com";
const PASSWORD: &str = "Quartz-Lantern-Orbit-7193";

struct TestAuth {
    auth: SelfManaged,
    admin: User,
    admin_bearer: Authorization<Bearer>,
    _temp_dir: TempDir,
}

impl TestAuth {
    async fn new() -> Self {
        let temp_dir = tempfile::tempdir().unwrap();
        let base_url = Url::parse("http://127.0.0.1").unwrap();
        let auth = SelfManaged::new(temp_dir.path(), &None, &base_url, false, &Events::new()).await.unwrap();
        auth.init(EMAIL.to_owned(), PASSWORD.to_owned()).await.unwrap();
        let session = auth.signin(EMAIL.to_owned(), PASSWORD.to_owned()).await.unwrap();
        Self { auth, admin: session.user, admin_bearer: Authorization::bearer(&session.access_token).unwrap(), _temp_dir: temp_dir }
    }

    fn db(&self) -> toasty::Db {
        self.auth.auth_db.clone()
    }

    async fn service_user(&self, service_name: &str, role_id: RoleId) -> ServiceUser {
        self.auth.create_service_user(&self.admin_bearer, service_name.to_owned(), role_id).await.unwrap()
    }

    async fn service_token(&self, service_user: &ServiceUser, expires_at: Option<Timestamp>) -> (ServiceToken, Authorization<Bearer>) {
        let created = self.create(service_user, expires_at).await;
        let bearer = bearer(created.expose_secret());
        (created.service_token, bearer)
    }

    async fn create(&self, service_user: &ServiceUser, expires_at: Option<Timestamp>) -> CreatedServiceToken {
        self.auth.create_service_token(&self.admin_bearer, service_user.id, "nightly".to_owned(), expires_at).await.unwrap()
    }

    /// Someone signed in with the role `role_id`.
    async fn user(&self, email: &str, role_id: RoleId) -> Authorization<Bearer> {
        let invite = self.auth.create_user(&self.admin_bearer, email.to_owned(), role_id).await.unwrap();
        let token = invite.delivery.unsent_link().unwrap().rsplit('/').next().unwrap().to_owned();
        bearer(&self.auth.accept_invite(token, PASSWORD.to_owned()).await.unwrap().access_token)
    }

    async fn role(&self, name: &str, permission_types: &[PermissionType]) -> RoleId {
        let role = self.auth.create_role(&self.admin_bearer, name).await.unwrap();
        self.auth.set_role_permissions(&self.admin_bearer, role.id, permission_types.iter().cloned().collect()).await.unwrap();
        role.id
    }

    async fn stored(&self, id: ServiceTokenId) -> Option<ServiceToken> {
        ServiceToken::filter_by_id(id).first().exec(&mut self.db()).await.unwrap()
    }
}

fn bearer(token: &str) -> Authorization<Bearer> {
    Authorization::bearer(token).unwrap()
}

/// The status and message of a refusal.
#[track_caller]
fn refusal<T>(result: Result<T, anyhow::Error>) -> (StatusCode, String) {
    let Err(err) = result else { panic!("It wasn't refused") };
    let err = err.downcast::<HttpError>().unwrap();
    (err.status, err.message.unwrap_or_default())
}

#[tokio::test]
async fn only_the_hash_of_a_token_is_stored() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("jenkins", RoleId::DEVELOPER).await;
    let created = test.create(&service_user, None).await;

    let random = created.expose_secret().strip_prefix("pvcs_").unwrap();
    assert_eq!(random.len(), SERVICE_TOKEN_LENGTH);
    let stored = test.stored(created.service_token.id).await.unwrap();
    assert_eq!(stored, created.service_token);
    assert_eq!(stored.encrypted_token, SelfManaged::hash_link_token(created.expose_secret()));
    assert!(!format!("{stored:?} {created:?}").contains(random));

    // Nor is the hash given to clients
    assert!(!serde_json::to_string(&stored).unwrap().contains(&stored.encrypted_token));

    assert_ne!(test.create(&service_user, None).await.expose_secret(), created.expose_secret());
}

#[tokio::test]
async fn a_token_is_accepted_until_it_expires() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("jenkins", RoleId::DEVELOPER).await;
    let (service_token, bearer) = test.service_token(&service_user, Some(Timestamp::now() + Duration::from_hours(1))).await;

    let caller = test.auth.authenticate(&bearer).await.unwrap();
    assert_eq!(caller, Caller { id: service_user.id, name: "jenkins".to_owned() });

    toasty::update!(ServiceToken::filter_by_id(service_token.id) { expires_at: Some(Timestamp::now()) }).exec(&mut test.db()).await.unwrap();
    assert_eq!(refusal(test.auth.authenticate(&bearer).await), (StatusCode::UNAUTHORIZED, "This service token has expired".to_owned()));
}

#[tokio::test]
async fn an_unknown_or_deleted_token_is_refused() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("jenkins", RoleId::DEVELOPER).await;
    let (service_token, deleted) = test.service_token(&service_user, None).await;
    ServiceToken::filter_by_id(service_token.id).delete().exec(&mut test.db()).await.unwrap();

    // The hash isn't a token either
    for bearer in [deleted, bearer("pvcs_"), bearer(&format!("pvcs_{}", service_token.encrypted_token))] {
        assert_eq!(refusal(test.auth.authenticate(&bearer).await), (StatusCode::UNAUTHORIZED, "This service token is not valid".to_owned()));
    }
}

#[tokio::test]
async fn a_deleted_service_users_token_is_refused() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("jenkins", RoleId::DEVELOPER).await;
    let other = test.service_user("teamcity", RoleId::DEVELOPER).await;
    let (_, bearer) = test.service_token(&service_user, None).await;
    let (_, other_bearer) = test.service_token(&other, None).await;

    ServiceUser::filter_by_id(service_user.id).delete().exec(&mut test.db()).await.unwrap();
    assert_eq!(refusal(test.auth.authenticate(&bearer).await).0, StatusCode::UNAUTHORIZED);
    test.auth.authenticate(&other_bearer).await.unwrap();
}

#[tokio::test]
async fn when_a_token_was_last_used_is_saved_once_a_minute() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("jenkins", RoleId::DEVELOPER).await;
    let (service_token, bearer) = test.service_token(&service_user, None).await;
    assert_eq!(service_token.last_used_at, None);

    test.auth.authenticate(&bearer).await.unwrap();
    let first = test.stored(service_token.id).await.unwrap().last_used_at.unwrap();
    assert!(first >= service_token.created_at);

    test.auth.authenticate(&bearer).await.unwrap();
    assert_eq!(test.stored(service_token.id).await.unwrap().last_used_at, Some(first));

    let a_minute_ago = first - Duration::from_mins(1);
    toasty::update!(ServiceToken::filter_by_id(service_token.id) { last_used_at: Some(a_minute_ago) }).exec(&mut test.db()).await.unwrap();
    test.auth.authenticate(&bearer).await.unwrap();
    assert!(test.stored(service_token.id).await.unwrap().last_used_at.unwrap() >= first);
}

#[tokio::test]
async fn a_token_is_only_made_for_a_service_user_its_maker_outranks() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("jenkins", RoleId::DEVELOPER).await;
    let admin_service_user = test.service_user("root", RoleId::ADMIN).await;
    let make = |bearer, service_user_id: UserId, expires_at: Option<Timestamp>| test.auth.create_service_token(bearer, service_user_id, "nightly".to_owned(), expires_at);

    // Someone who signs in has none
    assert_eq!(refusal(make(&test.admin_bearer, test.admin.id, None).await).0, StatusCode::NOT_FOUND);
    assert_eq!(refusal(make(&test.admin_bearer, service_user.id, Some(Timestamp::now())).await).0, StatusCode::BAD_REQUEST);

    let keeper_role = test.role("Keeper", &[ROLE_DEVELOPER_DEFAULT_PERMISSIONS, &[PermissionType::ServiceUserEdit]].concat()).await;
    let keeper = test.user("keeper@example.com", keeper_role).await;
    assert_eq!(refusal(make(&keeper, admin_service_user.id, None).await), (StatusCode::FORBIDDEN, "You cannot make a token for a service user with permissions you do not have".to_owned()));
    make(&keeper, service_user.id, None).await.unwrap();

    assert_eq!(ServiceToken::all().exec(&mut test.db()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_service_token_is_not_someone_signed_in() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("root", RoleId::ADMIN).await;
    let (_, bearer) = test.service_token(&service_user, None).await;

    assert_eq!(refusal(test.auth.authenticate_user(&bearer).await).0, StatusCode::FORBIDDEN);
    // So one that leaked can't make others, which would outlive it
    assert_eq!(refusal(test.auth.create_service_token(&bearer, service_user.id, "nightly".to_owned(), None).await).0, StatusCode::FORBIDDEN);
    assert_eq!(test.auth.authenticate_user(&test.admin_bearer).await.unwrap().id, test.admin.id);
}

#[tokio::test]
async fn a_service_user_needs_a_name_of_its_own_and_a_role() {
    let test = TestAuth::new().await;
    test.service_user("jenkins", RoleId::DEVELOPER).await;
    let make = |service_name: &str, role_id: RoleId| test.auth.create_service_user(&test.admin_bearer, service_name.to_owned(), role_id);

    // Spaces around a name are left out of it
    assert_eq!(refusal(make(" jenkins ", RoleId::DEVELOPER).await).0, StatusCode::CONFLICT);
    assert_eq!(refusal(make(" ", RoleId::DEVELOPER).await), (StatusCode::BAD_REQUEST, "Enter a name".to_owned()));
    assert_eq!(refusal(make("jenkins@example.com", RoleId::DEVELOPER).await).0, StatusCode::BAD_REQUEST);
    assert_eq!(refusal(make("teamcity", RoleId::new(&Timestamp::now())).await).0, StatusCode::BAD_REQUEST);
    make("teamcity", RoleId::DEVELOPER).await.unwrap();
}

/// It would be left with no role, so with no permissions.
#[tokio::test]
async fn a_service_users_role_cannot_be_deleted() {
    let test = TestAuth::new().await;
    let role = test.auth.create_role(&test.admin_bearer, "CI").await.unwrap();
    let service_user = test.service_user("jenkins", role.id).await;

    let deleted = test.auth.delete_role(&test.admin_bearer, role.id).await;
    assert_eq!(refusal(deleted), (StatusCode::CONFLICT, "Move any service users out of that role before deleting it".to_owned()));

    ServiceUser::filter_by_id(service_user.id).delete().exec(&mut test.db()).await.unwrap();
    test.auth.delete_role(&test.admin_bearer, role.id).await.unwrap();
}

/// No one can sign in as it, so the server would be left with no admin who can use its web pages.
#[tokio::test]
async fn a_service_user_is_not_the_admin_the_server_needs() {
    let test = TestAuth::new().await;
    let (_, bearer) = test.service_token(&test.service_user("root", RoleId::ADMIN).await, None).await;

    let demoted = test.auth.set_user_role(&bearer, test.admin.id, RoleId::DEVELOPER).await;
    assert_eq!(refusal(demoted), (StatusCode::CONFLICT, "The server needs at least one active admin".to_owned()));
}

#[tokio::test]
async fn deleting_a_service_user_deletes_only_its_tokens() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("jenkins", RoleId::DEVELOPER).await;
    let other = test.service_user("teamcity", RoleId::DEVELOPER).await;
    let (first, bearer) = test.service_token(&service_user, None).await;
    let (second, _) = test.service_token(&service_user, None).await;
    let (kept, other_bearer) = test.service_token(&other, None).await;

    test.auth.delete_service_user(&test.admin_bearer, service_user.id).await.unwrap();
    assert_eq!((test.stored(first.id).await, test.stored(second.id).await), (None, None));
    assert_eq!(refusal(test.auth.authenticate(&bearer).await).0, StatusCode::UNAUTHORIZED);
    assert_eq!(test.stored(kept.id).await, Some(kept));
    test.auth.authenticate(&other_bearer).await.unwrap();

    assert_eq!(refusal(test.auth.delete_service_user(&test.admin_bearer, service_user.id).await).0, StatusCode::NOT_FOUND);
}

/// Otherwise someone with a token could give themself any role.
#[tokio::test]
async fn a_service_user_only_gets_a_role_its_editor_outranks() {
    let test = TestAuth::new().await;
    let keeper_role = test.role("Keeper", &[PermissionType::ServiceUserEdit, PermissionType::CommitList]).await;
    let ci_role = test.role("CI", &[PermissionType::CommitList]).await;
    let keeper = test.user("keeper@example.com", keeper_role).await;
    let service_user = test.service_user("jenkins", ci_role).await;
    let admin_service_user = test.service_user("root", RoleId::ADMIN).await;
    let set = |bearer, service_user_id: UserId, role_id: RoleId| test.auth.set_service_user_role(bearer, service_user_id, role_id);

    assert_eq!(refusal(set(&keeper, service_user.id, RoleId::DEVELOPER).await), (StatusCode::FORBIDDEN, "You cannot give a service user a role with permissions you do not have".to_owned()));
    assert_eq!(refusal(set(&keeper, admin_service_user.id, ci_role).await), (StatusCode::FORBIDDEN, "You cannot change the role of a service user with permissions you do not have".to_owned()));
    // Someone who signs in isn't a service user
    let keeper_id = test.auth.authenticate(&keeper).await.unwrap().id;
    assert_eq!(refusal(set(&test.admin_bearer, keeper_id, ci_role).await).0, StatusCode::NOT_FOUND);
    assert_eq!(refusal(set(&test.admin_bearer, service_user.id, RoleId::new(&Timestamp::now())).await).0, StatusCode::NOT_FOUND);

    assert_eq!(set(&keeper, service_user.id, keeper_role).await.unwrap().role_id, keeper_role);

    let (_, bearer) = test.service_token(&service_user, None).await;
    assert_eq!(refusal(set(&bearer, service_user.id, ci_role).await).0, StatusCode::BAD_REQUEST);
    assert_eq!(refusal(test.auth.delete_service_user(&bearer, service_user.id).await).0, StatusCode::BAD_REQUEST);
    let roles = test.auth.get_all_service_users(&test.admin_bearer).await.unwrap().into_iter().map(|service_user| service_user.role_id).collect::<Vec<_>>();
    assert_eq!(roles, [keeper_role, RoleId::ADMIN], "by name");
}
