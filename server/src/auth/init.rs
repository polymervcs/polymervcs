use common::{auth::{role::{ROLE_ADMIN_ID, Role}, signin::Signin, user::User, userrole::UserRole, validate_password}, db::user::UserId};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;

use crate::auth::Auth;

impl Auth {
    pub(crate) async fn init(&self, signin: Signin) -> Result<(), anyhow::Error> {
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer, base_url: _ } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let mut auth_db = auth_db.clone();

        if User::all().first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Server already has at least one user").into());
        }

        if let Err(_) = validate_password(&signin.password) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        let admin_role = Role::get_by_id(&mut auth_db, ROLE_ADMIN_ID).await?;
        
        let now = Timestamp::now();
        let user_id = UserId::new(&now);
        let mut tx = auth_db.transaction().await?;
        {
            toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
                email: &signin.email,
                encrypted_password: bcrypt::hash(&signin.password, bcrypt::DEFAULT_COST)?,
                created_at: now,
                updated_at: now,
                confirmed_at: Some(now),
            }).exec(&mut tx).await?;
            toasty::create!(UserRole {
                user_id,
                role_id: admin_role.id,
            }).exec(&mut tx).await?;
        }
        tx.commit().await?;

        // // A failed welcome email must not fail init - the user account already exists.
        // if let Err(e) = mailer.send_init_welcome(&signin.email).await {
        //     error!("Could not send welcome email to {}: {e:?}", signin.email);
        // }

        Ok(())
    }

    pub(crate) async fn needs_init(&self) -> Result<bool, anyhow::Error> {
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer: _, base_url: _ } = &self else {
            return Ok(false);
        };

        let mut auth_db = auth_db.clone();

        Ok(User::all().first().exec(&mut auth_db).await?.is_none())
    }
}