use common::{auth::{AUTH_TOKEN_TTL, IAuth, REFRESH_TOKEN_TTL, loginsession::LoginSession, refreshtoken::RefreshToken, requiredclaims::RequiredClaims, session::Session, user::User}, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use jsonwebtoken::{Algorithm, Header};

use crate::auth::{SelfManaged, selfmanaged::{REFRESH_TOKEN_LENGTH, TOKEN_AUDIENCE, TOKEN_ISSUER}};

struct Refresh<S> { state: S }
struct RefreshTokenExists<'a> { auth: &'a SelfManaged }
struct RefreshBearerTokenIsValid<'a> { auth: &'a SelfManaged, refresh_token: RefreshToken }
struct RefreshTokensMatch<'a> { auth: &'a SelfManaged, refresh_token: RefreshToken, claims: RequiredClaims }
struct RefreshIsNotRevoked<'a> { auth: &'a SelfManaged, refresh_token: RefreshToken }
struct RefreshIsNotExpired<'a> { auth: &'a SelfManaged, refresh_token: RefreshToken }
struct RefreshSessionAndUserExist<'a> { auth: &'a SelfManaged, refresh_token: RefreshToken }
struct RefreshUserIsConfirmed<'a> { auth: &'a SelfManaged, refresh_token: RefreshToken, session: Session, user: User }
struct RefreshReady<'a> { auth: &'a SelfManaged, refresh_token: RefreshToken, session: Session, user: User }

impl<'a> Refresh<RefreshTokenExists<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: RefreshTokenExists { auth } }
    }
    pub async fn check(self, refresh_token: &str) -> Result<Refresh<RefreshBearerTokenIsValid<'a>>, anyhow::Error> {
        let Self { state: RefreshTokenExists { auth } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(refresh_token) = RefreshToken::filter(RefreshToken::fields().token().eq(refresh_token))
            .first()
            .exec(&mut auth_db).await? else {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
        };

        Ok(Refresh { state: RefreshBearerTokenIsValid { auth, refresh_token } })
    }
}

impl<'a> Refresh<RefreshBearerTokenIsValid<'a>> {
    pub fn check(self, bearer_token: &str) -> Result<Refresh<RefreshTokensMatch<'a>>, anyhow::Error> {
        let Self { state: RefreshBearerTokenIsValid { auth, refresh_token } } = self;

        let Ok(claims) = auth.decode_claims(bearer_token) else {
            return Err(HttpError{ status: StatusCode::BAD_REQUEST, message: Some("Invalid Bearer Token".into())}.into());
        };

        Ok(Refresh { state: RefreshTokensMatch { auth, refresh_token, claims } })
    }
}

impl<'a> Refresh<RefreshTokensMatch<'a>> {
    pub fn check(self) -> Result<Refresh<RefreshIsNotRevoked<'a>>, anyhow::Error> {
        let Self { state: RefreshTokensMatch { auth, refresh_token, claims } } = self;

        if refresh_token.session_id != claims.session_id || refresh_token.user_id != claims.user_id {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Refresh Token does not match Bearer Token".into())}.into());
        };

        Ok(Refresh { state: RefreshIsNotRevoked { auth, refresh_token } })
    }
}

impl<'a> Refresh<RefreshIsNotRevoked<'a>> {
    pub async fn check(self) -> Result<Refresh<RefreshIsNotExpired<'a>>, anyhow::Error> {
        let Self { state: RefreshIsNotRevoked { auth, refresh_token } } = self;

        if refresh_token.revoked_at.is_some() {
            let mut auth_db = auth.auth_db.clone();
            warn!("Replayed RefreshToken presented for session {:?} - revoking the session", &refresh_token.session_id);
            let mut tx = auth_db.transaction().await?; {
                RefreshToken::filter(RefreshToken::fields().session_id().eq(&refresh_token.session_id))
                    .delete()
                    .exec(&mut tx).await?;
                Session::filter_by_id(&refresh_token.session_id)
                    .delete()
                    .exec(&mut tx).await?;
            }
            tx.commit().await?;
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
        }

        Ok(Refresh { state: RefreshIsNotExpired { auth, refresh_token } })
    }
}

impl<'a> Refresh<RefreshIsNotExpired<'a>> {
    pub fn check(self) -> Result<Refresh<RefreshSessionAndUserExist<'a>>, anyhow::Error> {
        let Self { state: RefreshIsNotExpired { auth, refresh_token } } = self;

        // spawn_clear_expired may not have run yet
        if refresh_token.expires_at <= Timestamp::now() {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Expired Refresh Token".into())}.into());
        }

        Ok(Refresh { state: RefreshSessionAndUserExist { auth, refresh_token } })
    }
}

impl<'a> Refresh<RefreshSessionAndUserExist<'a>> {
    pub async fn check(self) -> Result<Refresh<RefreshUserIsConfirmed<'a>>, anyhow::Error> {
        let Self { state: RefreshSessionAndUserExist { auth, refresh_token } } = self;
        let mut auth_db = auth.auth_db.clone();

        let (Some(session), Some(user)) = toasty::batch((
            Session::filter_by_id(&refresh_token.session_id).first(),
            User::filter_by_id(&refresh_token.user_id).first(),
        ))
        .exec(&mut auth_db).await? else {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
        };

        Ok(Refresh { state: RefreshUserIsConfirmed { auth, refresh_token, session, user } })
    }
}

impl<'a> Refresh<RefreshUserIsConfirmed<'a>> {
    pub fn check(self) -> Result<Refresh<RefreshReady<'a>>, anyhow::Error> {
        let Self { state: RefreshUserIsConfirmed { auth, refresh_token, session, user } } = self;

        user.confirmed_at.or_unauthorized("User must confirm email.")?;

        Ok(Refresh { state: RefreshReady { auth, refresh_token, session, user } })
    }
}

impl<'a> Refresh<RefreshReady<'a>> {
    pub async fn refresh(self) -> Result<LoginSession, anyhow::Error> {
        let Self { state: RefreshReady { auth, refresh_token, session, user } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let expires_at = now + AUTH_TOKEN_TTL;
        let refresh_expires_at = now + REFRESH_TOKEN_TTL;

        let mut tx = auth_db.transaction().await?;
        let refresh_token = {
            toasty::update!(RefreshToken::filter_by_id(refresh_token.id) {
                revoked_at: now,
            }).exec(&mut tx).await?;
            toasty::update!(Session::filter_by_id(&session.id) {
                updated_at: now,
                refreshed_at: now,
            }).exec(&mut tx).await?;
            toasty::create!(RefreshToken {
                token: random_alphanumeric(REFRESH_TOKEN_LENGTH),
                user_id: user.id.clone(),
                session_id: session.id.clone(),
                created_at: now,
                expires_at: refresh_expires_at,
            }).exec(&mut tx).await?
        };
        tx.commit().await?;

        let access_token = jsonwebtoken::encode(
            &Header::new(Algorithm::HS256),
            &RequiredClaims {
                iss: TOKEN_ISSUER.to_string(),
                aud: TOKEN_AUDIENCE.to_string(),
                exp: expires_at.as_second(),
                iat: now.as_second(),
                sub: user.id.clone(),
                role: "authenticated".to_string(),
                aal: session.aal.clone(),
                user_id: user.id.clone(),
                session_id: session.id,
                email: user.email.clone(),
                phone: "".to_string(),
                is_anonymous: false,
            },
            &auth.enc,
        )?;

        Ok(LoginSession {
            access_token,
            token_type: "Bearer".to_string(),
            expires_at,
            refresh_token: refresh_token.token,
            user,
        })
    }
}

impl SelfManaged {
    pub(crate) async fn refresh(&self, refresh_token: &str, bearer_token: &str) -> Result<LoginSession, anyhow::Error> {
        let token_exists = Refresh::<RefreshTokenExists>::new(self);
        let bearer_token_is_valid = token_exists.check(refresh_token).await?;
        let tokens_match = bearer_token_is_valid.check(bearer_token)?;
        let is_not_revoked = tokens_match.check()?;
        let is_not_expired = is_not_revoked.check().await?;
        let session_and_user_exist = is_not_expired.check()?;
        let user_is_confirmed = session_and_user_exist.check().await?;
        let ready = user_is_confirmed.check()?;
        ready.refresh().await
    }
}
