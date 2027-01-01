use common::{auth::{caller::Caller, createdservicetoken::CreatedServiceToken, permission::PermissionType, servicetoken::{SERVICE_TOKEN_PREFIX, ServiceToken, ServiceTokenId}, serviceuser::ServiceUser, user::User, validation::servicename::ServiceName}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use jiff::Timestamp;
use secrecy::{ExposeSecret, SecretString};

use crate::{
    auth::{SelfManaged, selfmanaged::serviceuser::parse_service_name},
    events::{details::{servicetokencreated::ServiceTokenCreated, servicetokenrevoked::ServiceTokenRevoked}, event::Event, eventdetails::EventDetails, operation::Operation},
};

const SERVICE_TOKEN_LENGTH: usize = 48;

struct GetAllServiceTokens<S> { state: S }
struct GetAllServiceTokensIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllServiceTokensHasPermission<'a> { auth: &'a SelfManaged, user: Caller }
struct GetAllServiceTokensReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllServiceTokens<GetAllServiceTokensIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllServiceTokensIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetAllServiceTokens<GetAllServiceTokensHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllServiceTokensIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(GetAllServiceTokens { state: GetAllServiceTokensHasPermission { auth, user } })
    }
}

impl<'a> GetAllServiceTokens<GetAllServiceTokensHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetAllServiceTokens<GetAllServiceTokensReady<'a>>, anyhow::Error> {
        let Self { state: GetAllServiceTokensHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetAllServiceTokens, &[PermissionType::ServiceUserEdit].into()).await?;
        Ok(GetAllServiceTokens { state: GetAllServiceTokensReady { auth } })
    }
}

impl<'a> GetAllServiceTokens<GetAllServiceTokensReady<'a>> {
    pub async fn get_all_service_tokens(self) -> Result<Vec<ServiceToken>, anyhow::Error> {
        let Self { state: GetAllServiceTokensReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        let mut service_tokens = ServiceToken::all().exec(&mut auth_db).await?;
        service_tokens.sort_by_key(|service_token| service_token.created_at);
        Ok(service_tokens)
    }
}

struct CreateServiceToken<S> { state: S }
struct CreateServiceTokenIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CreateServiceTokenHasPermission<'a> { auth: &'a SelfManaged, created_by: User }
struct CreateServiceTokenServiceUserExists<'a> { auth: &'a SelfManaged, created_by: User }
struct CreateServiceTokenOutranksServiceUser<'a> { auth: &'a SelfManaged, created_by: User, service_user: ServiceUser }
struct CreateServiceTokenNameIsValid<'a> { auth: &'a SelfManaged, created_by: User, service_user: ServiceUser }
struct CreateServiceTokenExpiresLater<'a> { auth: &'a SelfManaged, created_by: User, service_user: ServiceUser, name: ServiceName }
struct CreateServiceTokenReady<'a> { auth: &'a SelfManaged, created_by: User, service_user: ServiceUser, name: ServiceName, expires_at: Option<Timestamp> }

impl<'a> CreateServiceToken<CreateServiceTokenIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CreateServiceTokenIsAuthenticated { auth } }
    }
    // Only someone who's signed in, as a leaked token that could make others would outlive being revoked
    pub async fn check_is_signed_in(self, bearer: &Authorization<Bearer>) -> Result<CreateServiceToken<CreateServiceTokenHasPermission<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenIsAuthenticated { auth } } = self;
        let created_by = auth.authenticate_user(bearer).await?;
        Ok(CreateServiceToken { state: CreateServiceTokenHasPermission { auth, created_by } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<CreateServiceToken<CreateServiceTokenServiceUserExists<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenHasPermission { auth, created_by } } = self;
        auth.check_permission_to(&created_by.id, Operation::CreateServiceToken, &[PermissionType::ServiceUserEdit].into()).await?;
        Ok(CreateServiceToken { state: CreateServiceTokenServiceUserExists { auth, created_by } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenServiceUserExists<'a>> {
    pub async fn check_service_user_exists(self, service_user_id: UserId) -> Result<CreateServiceToken<CreateServiceTokenOutranksServiceUser<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenServiceUserExists { auth, created_by } } = self;
        let service_user = auth.find_service_user(service_user_id).await?;
        Ok(CreateServiceToken { state: CreateServiceTokenOutranksServiceUser { auth, created_by, service_user } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenOutranksServiceUser<'a>> {
    // Like password resets, whoever makes a token can use it, so only allow it for service users that can't do anything they
    // can't already do.
    pub async fn check_outranks_service_user(self) -> Result<CreateServiceToken<CreateServiceTokenNameIsValid<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenOutranksServiceUser { auth, created_by, service_user } } = self;
        auth.check_has_permissions_of_role(&created_by.id, Operation::CreateServiceToken, &service_user.role_id, "You cannot make a token for a service user with permissions you do not have").await?;
        Ok(CreateServiceToken { state: CreateServiceTokenNameIsValid { auth, created_by, service_user } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenNameIsValid<'a>> {
    pub fn check_name_is_valid(self, name: String) -> Result<CreateServiceToken<CreateServiceTokenExpiresLater<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenNameIsValid { auth, created_by, service_user } } = self;
        let name = parse_service_name(name)?;
        Ok(CreateServiceToken { state: CreateServiceTokenExpiresLater { auth, created_by, service_user, name } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenExpiresLater<'a>> {
    pub fn check_expires_later(self, expires_at: Option<Timestamp>) -> Result<CreateServiceToken<CreateServiceTokenReady<'a>>, anyhow::Error> {
        let Self { state: CreateServiceTokenExpiresLater { auth, created_by, service_user, name } } = self;

        if expires_at.is_some_and(|expires_at| expires_at <= Timestamp::now()) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Choose an expiry that's in the future").into());
        }

        Ok(CreateServiceToken { state: CreateServiceTokenReady { auth, created_by, service_user, name, expires_at } })
    }
}

impl<'a> CreateServiceToken<CreateServiceTokenReady<'a>> {
    pub async fn create_service_token(self) -> Result<CreatedServiceToken, anyhow::Error> {
        let Self { state: CreateServiceTokenReady { auth, created_by, service_user, name, expires_at } } = self;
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
        auth.events.publish(Event::new(None, Some(created_by.id), EventDetails::ServiceTokenCreated(ServiceTokenCreated {
            service_token: service_token.clone().into(),
            service_user: service_user.clone().into(),
            expires_at,
        })));

        info!("{} made the {} token for the {} service user", created_by.email, service_token.name, service_user.name);

        Ok(CreatedServiceToken::new(service_token, token))
    }
}

struct RevokeServiceToken<S> { state: S }
struct RevokeServiceTokenIsAuthenticated<'a> { auth: &'a SelfManaged, service_token_id: ServiceTokenId }
struct RevokeServiceTokenHasPermission<'a> { auth: &'a SelfManaged, service_token_id: ServiceTokenId, revoked_by: Caller }
struct RevokeServiceTokenReady<'a> { auth: &'a SelfManaged, service_token_id: ServiceTokenId, revoked_by: Caller }

impl<'a> RevokeServiceToken<RevokeServiceTokenIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, service_token_id: ServiceTokenId) -> Self {
        Self { state: RevokeServiceTokenIsAuthenticated { auth, service_token_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<RevokeServiceToken<RevokeServiceTokenHasPermission<'a>>, anyhow::Error> {
        let Self { state: RevokeServiceTokenIsAuthenticated { auth, service_token_id } } = self;
        let revoked_by = auth.authenticate(bearer).await?;
        Ok(RevokeServiceToken { state: RevokeServiceTokenHasPermission { auth, service_token_id, revoked_by } })
    }
}

impl<'a> RevokeServiceToken<RevokeServiceTokenHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<RevokeServiceToken<RevokeServiceTokenReady<'a>>, anyhow::Error> {
        let Self { state: RevokeServiceTokenHasPermission { auth, service_token_id, revoked_by } } = self;
        auth.check_permission_to(&revoked_by.id, Operation::RevokeServiceToken, &[PermissionType::ServiceUserEdit].into()).await?;
        Ok(RevokeServiceToken { state: RevokeServiceTokenReady { auth, service_token_id, revoked_by } })
    }
}

impl<'a> RevokeServiceToken<RevokeServiceTokenReady<'a>> {
    pub async fn revoke_service_token(self) -> Result<(), anyhow::Error> {
        let Self { state: RevokeServiceTokenReady { auth, service_token_id, revoked_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let mut tx = auth_db.transaction().await?;
        let (service_token, service_user) = {
            let Some(service_token) = ServiceToken::filter_by_id(service_token_id).first().exec(&mut tx).await? else {
                return Err(HttpError::new(StatusCode::NOT_FOUND, "That service token no longer exists").into());
            };
            let service_user = ServiceUser::filter_by_id(service_token.service_user_id).first().exec(&mut tx).await?;
            ServiceToken::filter_by_id(service_token_id).delete().exec(&mut tx).await?;
            (service_token, service_user)
        };
        tx.commit().await?;

        // One made just as its service user was deleted has none, and never worked
        let Some(service_user) = service_user else { return Ok(()); };
        auth.events.publish(Event::new(None, Some(revoked_by.id), EventDetails::ServiceTokenRevoked(ServiceTokenRevoked {
            service_token: service_token.clone().into(),
            service_user: service_user.clone().into(),
        })));

        info!("{} revoked the {} token of the {} service user", revoked_by.name, service_token.name, service_user.name);

        Ok(())
    }
}

impl SelfManaged {
    pub(crate) async fn get_all_service_tokens(&self, bearer: &Authorization<Bearer>) -> Result<Vec<ServiceToken>, anyhow::Error> {
        GetAllServiceTokens::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_all_service_tokens().await
    }

    pub(crate) async fn create_service_token(&self, bearer: &Authorization<Bearer>, service_user_id: UserId, name: String, expires_at: Option<Timestamp>) -> Result<CreatedServiceToken, anyhow::Error> {
        CreateServiceToken::new(self)
            .check_is_signed_in(bearer).await?
            .check_has_permission_to().await?
            .check_service_user_exists(service_user_id).await?
            .check_outranks_service_user().await?
            .check_name_is_valid(name)?
            .check_expires_later(expires_at)?
            .create_service_token().await
    }

    pub(crate) async fn revoke_service_token(&self, bearer: &Authorization<Bearer>, service_token_id: ServiceTokenId) -> Result<(), anyhow::Error> {
        RevokeServiceToken::new(self, service_token_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .revoke_service_token().await
    }
}

#[cfg(test)]
#[path = "../../../../test/server/unit/auth/selfmanaged/servicetoken.rs"]
mod tests;
