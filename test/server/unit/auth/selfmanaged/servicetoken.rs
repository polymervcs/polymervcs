//! Making service users and their tokens, who may, and which tokens are accepted.

use std::time::Duration;

use common::auth::{caller::Caller, role::RoleId};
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
        self.auth.create_service_user(self.admin.clone().into(), name(service_name), role_id).await.unwrap()
    }

    async fn service_token(&self, service_user: &ServiceUser, expires_at: Option<Timestamp>) -> (ServiceToken, Authorization<Bearer>) {
        let (service_token, token) = self.auth.create_service_token(self.admin.clone(), service_user.id, name("nightly"), expires_at).await.unwrap();
        (service_token, bearer(token.expose_secret()))
    }

    async fn stored(&self, id: ServiceTokenId) -> Option<ServiceToken> {
        ServiceToken::filter_by_id(id).first().exec(&mut self.db()).await.unwrap()
    }
}

fn name(name: &str) -> ServiceName {
    ServiceName::try_new(name).unwrap()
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
    let (service_token, token) = test.auth.create_service_token(test.admin.clone(), service_user.id, name("nightly"), None).await.unwrap();

    let random = token.expose_secret().strip_prefix("pvcs_").unwrap();
    assert_eq!(random.len(), SERVICE_TOKEN_LENGTH);
    let stored = test.stored(service_token.id).await.unwrap();
    assert_eq!(stored, service_token);
    assert_eq!(stored.encrypted_token, SelfManaged::hash_link_token(token.expose_secret()));
    assert!(!format!("{stored:?}").contains(random));

    // Nor is the hash given to clients
    assert!(!serde_json::to_string(&stored).unwrap().contains(&stored.encrypted_token));

    let (_, other) = test.auth.create_service_token(test.admin.clone(), service_user.id, name("nightly"), None).await.unwrap();
    assert_ne!(other.expose_secret(), token.expose_secret());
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
    let make = |created_by: &User, service_user_id: UserId, expires_at: Option<Timestamp>| test.auth.create_service_token(created_by.clone(), service_user_id, name("nightly"), expires_at);

    // Someone who signs in has none
    assert_eq!(refusal(make(&test.admin, test.admin.id, None).await).0, StatusCode::NOT_FOUND);
    assert_eq!(refusal(make(&test.admin, service_user.id, Some(Timestamp::now())).await).0, StatusCode::BAD_REQUEST);

    let developer = test.auth.create_user(&test.admin_bearer, "dev@example.com".to_owned(), RoleId::DEVELOPER).await.unwrap().user;
    assert_eq!(refusal(make(&developer, admin_service_user.id, None).await), (StatusCode::FORBIDDEN, "You cannot make a token for a service user with permissions you do not have".to_owned()));
    make(&developer, service_user.id, None).await.unwrap();

    assert_eq!(ServiceToken::all().exec(&mut test.db()).await.unwrap().len(), 1);
}

#[tokio::test]
async fn a_service_token_is_not_someone_signed_in() {
    let test = TestAuth::new().await;
    let service_user = test.service_user("root", RoleId::ADMIN).await;
    let (_, bearer) = test.service_token(&service_user, None).await;

    assert_eq!(refusal(test.auth.authenticate_user(&bearer).await).0, StatusCode::FORBIDDEN);
    assert_eq!(test.auth.authenticate_user(&test.admin_bearer).await.unwrap().id, test.admin.id);
}

#[tokio::test]
async fn a_service_user_needs_a_name_of_its_own_and_a_role() {
    let test = TestAuth::new().await;
    test.service_user("jenkins", RoleId::DEVELOPER).await;
    let make = |service_name: &str, role_id: RoleId| test.auth.create_service_user(test.admin.clone().into(), name(service_name), role_id);

    assert_eq!(refusal(make("jenkins", RoleId::DEVELOPER).await).0, StatusCode::CONFLICT);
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
