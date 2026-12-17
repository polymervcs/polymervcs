use common::{auth::{REFRESH_TOKEN_TTL, loginsession::LoginSession, refreshtoken::RefreshToken, session::Session, user::User}, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use jsonwebtoken::{Algorithm, Header};

use crate::auth::{SelfManaged, selfmanaged::{AAL1, REFRESH_TOKEN_LENGTH, TOKEN_AUDIENCE, TOKEN_ISSUER}};

struct Signin<S> { state: S }
struct SigninUserExists<'a> { auth: &'a SelfManaged }
struct SigninPasswordIsValid<'a> { auth: &'a SelfManaged, user: User }
struct SigninUserIsConfirmed<'a> { auth: &'a SelfManaged, user: User }
struct SigninReady<'a> { auth: &'a SelfManaged, user: User }

impl<'a> Signin<SigninUserExists<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: SigninUserExists { auth } }
    }
    pub async fn check_user_exists(self, email: &str) -> Result<Signin<SigninPasswordIsValid<'a>>, anyhow::Error> {
        let Self { state: SigninUserExists { auth } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Ok(user) = User::get_by_email(&mut auth_db, email).await else {
            // Check against a dummy hash to prevent timing / enumeration attacks
            #[expect(clippy::let_underscore_must_use, reason = "it's only run for the time it takes")]
            let _ = bcrypt::verify("dummy", &auth.dummy_hash);
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Incorrect Login".into())}.into());
        };

        Ok(Signin { state: SigninPasswordIsValid { auth, user } })
    }
}

impl<'a> Signin<SigninPasswordIsValid<'a>> {
    pub fn check_password_is_valid(self, password: &str) -> Result<Signin<SigninUserIsConfirmed<'a>>, anyhow::Error> {
        let Self { state: SigninPasswordIsValid { auth, user } } = self;

        if !bcrypt::verify(password, &user.encrypted_password)? {
            return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Incorrect Login".into())}.into());
        }

        Ok(Signin { state: SigninUserIsConfirmed { auth, user } })
    }
}

impl<'a> Signin<SigninUserIsConfirmed<'a>> {
    pub fn check_user_is_confirmed(self) -> Result<Signin<SigninReady<'a>>, anyhow::Error> {
        let Self { state: SigninUserIsConfirmed { auth, user } } = self;

        user.confirmed_at.or_unauthorized("User must confirm email.")?;

        Ok(Signin { state: SigninReady { auth, user } })
    }
}

impl<'a> Signin<SigninReady<'a>> {
    pub async fn signin(self) -> Result<LoginSession, anyhow::Error> {
        use common::auth::{AUTH_TOKEN_TTL, requiredclaims::RequiredClaims};

        let Self { state: SigninReady { auth, user } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let expires_at = now + AUTH_TOKEN_TTL;
        let refresh_expires_at = now + REFRESH_TOKEN_TTL;

        let mut tx = auth_db.transaction().await?;
        let (session, refresh_token) = {
            toasty::update!(User::filter_by_id(user.id) {
                last_sign_in_at: now,
            }).exec(&mut tx).await?;
            let session = toasty::create!(Session {
                user_id: user.id.clone(),
                created_at: now,
                updated_at: now,
                aal: AAL1,
            }).exec(&mut tx).await?;
            let refresh_token = toasty::create!(RefreshToken {
                token: random_alphanumeric(REFRESH_TOKEN_LENGTH),
                user_id: user.id.clone(),
                session_id: session.id.clone(),
                created_at: now,
                expires_at: refresh_expires_at,
            }).exec(&mut tx).await?;
            (session, refresh_token)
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
                aal: AAL1.to_string(),
                user_id: user.id,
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
    pub(crate) async fn signin(&self, email: String, password: String) -> Result<LoginSession, anyhow::Error> {
        Signin::new(self)
            .check_user_exists(&email).await?
            .check_password_is_valid(&password)?
            .check_user_is_confirmed()?
            .signin().await
    }
}
