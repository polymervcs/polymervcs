use dioxus::{fullstack::extract::Extension, prelude::*};
use jiff::Timestamp;
use uuid::Uuid;

use common::{auth::{loginsession::LoginSession, REFRESH_TOKEN_TTL, refreshtoken::RefreshToken, Signin, User}, random_alphanumeric};

#[post("/api/signin", server_state: Extension<crate::ServerState>)]
pub(crate) async fn post_signin(signin: Signin) -> Result<LoginSession, anyhow::Error> {
    use jsonwebtoken::{Algorithm, Header};
    use crate::login::Login;

    Ok(match &server_state.login {
        Login::SelfManaged { db } => {
            use common::auth::{AUTH_TOKEN_TTL, requiredclaims::RequiredClaims};

            let mut db = db.clone();

            let user = User::get_by_email(&mut db, &signin.email).await
                .or_unauthorized("Incorrect Login")?;
            
            user.email_confirmed_at.or_unauthorized("User must confirm email.")?;

            let hash = bcrypt::hash(&signin.password, bcrypt::DEFAULT_COST)?;
            if !bcrypt::verify(&user.encrypted_password, &hash)? {
                return Err(HttpError{ status: StatusCode::UNAUTHORIZED, message: Some("Incorrect Login".into())}.into());
            }

            let now = Timestamp::now();
            let refresh_token = toasty::create!(RefreshToken {
                token: random_alphanumeric(32),
                user_id: user.id,
                created_at: now,
                expires_at: now + REFRESH_TOKEN_TTL,
            }).exec(&mut db).await?;

            let auth_token = jsonwebtoken::encode(
                &Header::new(Algorithm::EdDSA), 
                &RequiredClaims {
                    iss: "PolymerVCS Server".to_string(),
                    aud: "authenticated".to_string(),
                    exp: (now + AUTH_TOKEN_TTL).as_second(),
                    iat: now.as_second(),
                    sub: user.id.clone(),
                    role: "authenticated".to_string(),
                    aal: "aal1".to_string(),
                    session_id: Uuid::now_v7(),
                    email: user.email.clone(),
                    phone: "".to_string(),
                    is_anonymous: false,
                },
                key
            )?;

            LoginSession::default()
        },
        Login::PolymerVCS { client } => {
            client.post("https://polymervcs.com/api/v1/signin")
                .json(&signin)
                .send().await?
                .json::<LoginSession>().await?
        },
    })
}
