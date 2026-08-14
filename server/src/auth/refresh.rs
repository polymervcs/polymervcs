use common::{auth::{REFRESH_TOKEN_TTL, loginsession::LoginSession, refreshtoken::RefreshToken, session::Session, user::User}, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use jsonwebtoken::{Algorithm, Header};

use crate::auth::{Auth, REFRESH_TOKEN_LENGTH, TOKEN_AUDIENCE, TOKEN_ISSUER, decode_claims};

impl Auth {
    pub(crate) async fn refresh(&self, refresh_token: &str, bearer_token: &str) -> Result<LoginSession, anyhow::Error> {
        Ok(match &self {
            Auth::SelfManaged { enc, dec, auth_db, dummy_hash: _, mailer: _, base_url: _ } => {
                use common::auth::{AUTH_TOKEN_TTL, requiredclaims::RequiredClaims};

                let mut auth_db = auth_db.clone();

                let Some(refresh_token) = RefreshToken::filter(RefreshToken::fields().token().eq(refresh_token))
                    .first()
                    .exec(&mut auth_db).await? else {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                };

                let Ok(bearer_token_claims) = decode_claims(dec, bearer_token) else {
                    return Err(HttpError{ status: StatusCode::BAD_REQUEST, message: Some("Invalid Bearer Token".into())}.into());
                };

                if refresh_token.session_id != bearer_token_claims.session_id || refresh_token.user_id != bearer_token_claims.user_id {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Refresh Token does not match Bearer Token".into())}.into());
                };

                let session_id = refresh_token.session_id;
                let user_id = refresh_token.user_id;
                
                if refresh_token.revoked_at.is_some() {
                    warn!("Replayed RefreshToken presented for session {:?} - revoking the session", &session_id);
                    let mut tx = auth_db.transaction().await?; {
                        RefreshToken::filter(RefreshToken::fields().session_id().eq(&session_id))
                            .delete()
                            .exec(&mut tx).await?;
                        Session::filter_by_id(&session_id)
                            .delete()
                            .exec(&mut tx).await?;
                    }
                    tx.commit().await?;
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                }

                let now = Timestamp::now();

                // spawn_clear_expired may not have run yet
                if refresh_token.expires_at <= now {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Expired Refresh Token".into())}.into());
                }

                let (Some(session), Some(user)) = toasty::batch((
                    Session::filter_by_id(&session_id).first(),
                    User::filter_by_id(&user_id).first(),
                ))
                .exec(&mut auth_db).await? else {
                    return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Invalid Refresh Token".into())}.into());
                };

                user.confirmed_at.or_unauthorized("User must confirm email.")?;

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
                        session_id: &session_id.clone(),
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
                client.post("https://polymervcs.com/api/v1/refresh")
                    .json(&refresh_token)
                    .send().await?
                    .json::<LoginSession>().await?
            },
        })
    }

}