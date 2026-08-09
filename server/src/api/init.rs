use dioxus::{fullstack::extract::Extension, logger::tracing, prelude::*};

use crate::serverstate::ServerState;
#[cfg(feature = "server")]
use crate::auth::Auth;

#[post("/api/init", server_state: Extension<ServerState>)]
pub(crate) async fn post_init(email: String, password: String) -> Result<(), anyhow::Error> {
    use common::{auth::user::User, db::user::UserId};

    let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _ } = &server_state.login else {
        return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
    };

    let mut auth_db = auth_db.clone();

    if User::all().first().exec(&mut auth_db).await?.is_some() {
        return Err(HttpError::new(StatusCode::CONFLICT, "Server already has at least one user").into());
    }

    let now = jiff::Timestamp::now();
    toasty::create!(User {
        id: UserId::new(now),
        aud: "authenticated",
        role: "authenticated",
        email: &email,
        encrypted_password: bcrypt::hash(&password, bcrypt::DEFAULT_COST)?,
        created_at: now,
        updated_at: now,
        confirmed_at: Some(now),
    }).exec(&mut auth_db).await?;

    tracing::info!("Created first user {}", email);

    Ok(())
}
