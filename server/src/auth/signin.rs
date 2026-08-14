use common::{auth::{REFRESH_TOKEN_TTL, loginsession::LoginSession, refreshtoken::RefreshToken, session::Session, signin::Signin, user::User}, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use jsonwebtoken::{Algorithm, Header};

use crate::auth::{AAL1, Auth, REFRESH_TOKEN_LENGTH, TOKEN_AUDIENCE, TOKEN_ISSUER};

impl Auth {
    pub(crate) async fn signin(&self, signin: Signin) -> Result<LoginSession, anyhow::Error> {
        Ok(match &self {
            Auth::SelfManaged { enc, dec: _, auth_db, dummy_hash, mailer: _, base_url: _ } => {
                use common::auth::{AUTH_TOKEN_TTL, requiredclaims::RequiredClaims};

                let mut auth_db = auth_db.clone();

                let Ok(user) = User::get_by_email(&mut auth_db, &signin.email).await else {
                    // Check against a dummy hash to prevent timing / enumeration attacks
                    let _ = bcrypt::verify(&signin.password, &dummy_hash);
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Incorrect Login".into())}.into());
                };

                if !bcrypt::verify(&signin.password, &user.encrypted_password)? {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Incorrect Login".into())}.into());
                }

                user.confirmed_at.or_unauthorized("User must confirm email.")?;

                let now = Timestamp::now();
                let expires_at = now + AUTH_TOKEN_TTL;
                let refresh_expires_at = now + REFRESH_TOKEN_TTL;

                let mut tx = auth_db.transaction().await?;
                let (session, refresh_token) = {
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
                    enc,
                )?;

                LoginSession {
                    access_token,
                    token_type: "Bearer".to_string(),
                    expires_at,
                    refresh_token: refresh_token.token,
                    user,
                }
            },
            Auth::PolymerVCS { client } => {
                client.post("https://polymervcs.com/api/v1/signin")
                    .json(&signin)
                    .send().await?
                    .json::<LoginSession>().await?
            },
        })
    }
}
