use common::auth::signin::Signin;
use dioxus::{fullstack::extract::Extension, prelude::*};

use crate::serverstate::ServerState;
#[cfg(feature = "server")]
use crate::auth::Auth;

#[get("/api/needsinit", server_state: Extension<ServerState>)]
pub(crate) async fn get_needs_init() -> Result<bool, anyhow::Error> {
    use common::auth::user::User;

    // Users of a PolymerVCS-managed server live elsewhere, so there is nothing to initialize.
    let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _ } = &server_state.login else {
        return Ok(false);
    };

    let mut auth_db = auth_db.clone();

    Ok(User::all().first().exec(&mut auth_db).await?.is_none())
}

#[post("/api/init", server_state: Extension<ServerState>)]
pub(crate) async fn post_init(signin: Signin) -> Result<(), anyhow::Error> {
    use common::{auth::{signin::validate_password, user::User}, db::user::UserId};

    let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _ } = &server_state.login else {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
    };

    let mut auth_db = auth_db.clone();

    if User::all().first().exec(&mut auth_db).await?.is_some() {
        return Err(HttpError::new(StatusCode::CONFLICT, "Server already has at least one user").into());
    }

    if let Err(_) = validate_password(&signin.password) {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
    }

    let now = jiff::Timestamp::now();
    toasty::create!(User {
        id: UserId::new(now),
        aud: "authenticated",
        role: "authenticated",
        email: &signin.email,
        encrypted_password: bcrypt::hash(&signin.password, bcrypt::DEFAULT_COST)?,
        created_at: now,
        updated_at: now,
        confirmed_at: Some(now),
    }).exec(&mut auth_db).await?;

    // info!("Created first user {}", signin.email);

    Ok(())
}
