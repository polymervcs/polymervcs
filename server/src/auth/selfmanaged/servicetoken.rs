use common::{auth::{servicetoken::{SERVICE_TOKEN_PREFIX, ServiceToken, ServiceTokenId}, serviceuser::ServiceUser, user::User, validation::servicename::ServiceName}, db::user::UserId, random_alphanumeric};
use dioxus::prelude::*;
use jiff::Timestamp;
use secrecy::{ExposeSecret, SecretString};

use crate::{auth::SelfManaged, events::operation::Operation};

const SERVICE_TOKEN_LENGTH: usize = 48;

struct CreateServiceToken<S> { state: S }
struct CreateServiceTokenServiceUserExists<'a> { auth: &'a SelfManaged, created_by: User }
struct CreateServiceTokenOutranksServiceUser<'a> { auth: &'a SelfManaged, created_by: User, service_user: ServiceUser }
struct CreateServiceTokenExpiresLater<'a> { auth: &'a SelfManaged, created_by: User, service_user: ServiceUser }
struct CreateServiceTokenReady<'a> { auth: &'a SelfManaged, created_by: User, service_user: ServiceUser, expires_at: Option<Timestamp> }

impl<'a> CreateServiceToken<CreateServiceTokenServiceUserExists<'a>> {
    pub fn new(auth: &'a SelfManaged, created_by: User) -> Self {
        Self { state: CreateServiceTokenServiceUserExists { auth, created_by } }
    }
    pub async fn check_service_user_exists(self, service_user_id: UserId) -> Result<CreateServiceToken<CreateServiceTokenOutranksServiceUser<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenServiceUserExists { auth, created_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(service_user) = ServiceUser::filter_by_id(service_user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That service user no longer exists").into());
        };

        Ok(CreateServiceToken { state: CreateServiceTokenOutranksServiceUser { auth, created_by, service_user } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenOutranksServiceUser<'a>> {
    // Like password resets, whoever makes a token can use it, so only allow it for service users that can't do anything they
    // can't already do.
    pub async fn check_outranks_service_user(self) -> Result<CreateServiceToken<CreateServiceTokenExpiresLater<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenOutranksServiceUser { auth, created_by, service_user } } = self;
        auth.check_has_permissions_of_role(&created_by.id, Operation::CreateServiceToken, &service_user.role_id, "You cannot make a token for a service user with permissions you do not have").await?;
        Ok(CreateServiceToken { state: CreateServiceTokenExpiresLater { auth, created_by, service_user } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenExpiresLater<'a>> {
    pub fn check_expires_later(self, expires_at: Option<Timestamp>) -> Result<CreateServiceToken<CreateServiceTokenReady<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenExpiresLater { auth, created_by, service_user } } = self;

        if expires_at.is_some_and(|expires_at| expires_at <= Timestamp::now()) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Choose an expiry that's in the future").into());
        }

        Ok(CreateServiceToken { state: CreateServiceTokenReady { auth, created_by, service_user, expires_at } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenReady<'a>> {
    pub async fn create_service_token(self, name: ServiceName) -> Result<(ServiceToken, SecretString), anyhow::Error> {
        let Self { state: CreateServiceTokenReady { auth, created_by, service_user, expires_at } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let token = SecretString::from(format!("{SERVICE_TOKEN_PREFIX}{}", random_alphanumeric(SERVICE_TOKEN_LENGTH)));

        let service_token = toasty::create!(ServiceToken {
            id: ServiceTokenId::new(&now),
            service_user_id: service_user.id,
            name,
            encrypted_token: SelfManaged::hash_link_token(token.expose_secret()),
            created_at: now,
            expires_at,
        }).exec(&mut auth_db).await?;

        info!("{} made the {} token for the {} service user", created_by.email, service_token.name, service_user.name);

        Ok((service_token, token))
    }
}

impl SelfManaged {
    /// Gives the token itself too, which can't be read again, as only its hash is stored. `created_by` is a `User`, as a leaked
    /// token that could make others would outlive being revoked. Doesn't check that they have permission to.
    #[cfg_attr(not(test), expect(dead_code, reason = "no route makes service tokens yet"))]
    pub(crate) async fn create_service_token(&self, created_by: User, service_user_id: UserId, name: ServiceName, expires_at: Option<Timestamp>) -> Result<(ServiceToken, SecretString), anyhow::Error> {
        CreateServiceToken::new(self, created_by)
            .check_service_user_exists(service_user_id).await?
            .check_outranks_service_user().await?
            .check_expires_later(expires_at)?
            .create_service_token(name).await
    }
}

#[cfg(test)]
#[path = "../../../../test/server/unit/auth/selfmanaged/servicetoken.rs"]
mod tests;
