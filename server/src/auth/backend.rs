use std::path::PathBuf;

use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::async_trait;
use axum_login::{AuthnBackend, UserId};
use common::client::login::LoginArgs;

use crate::{error::Error, Auth, Database};

use super::userpasswords::UserPassword;

#[derive(Clone)]
pub struct Backend {
    pub auth: Auth,
    pub db: Database,
    pub blob_path: PathBuf,
}

impl Backend {
    pub fn new(auth: Auth, db: Database, blob_path: PathBuf) -> Self {
        Self { auth: auth.clone(), db: db.clone(), blob_path: blob_path.clone() }
    }
}

#[async_trait]
impl AuthnBackend for Backend {
    type User = UserPassword;
    type Credentials = LoginArgs;
    type Error = Error;

    async fn authenticate(
        &self,
        credentials: Self::Credentials,
    ) -> Result<Option<Self::User>, Self::Error> {
        let Some(user) = common::db::user::User::get(&self.db.0, &credentials.email) else {
            return Err(Error::WrongCredentialsError)
        };

        let Some(user_password) = UserPassword::get(&self.auth.0, &user.user_id) else {
            return Err(Error::WrongCredentialsError)
        };

        let Ok(parsed_hash) = PasswordHash::new(&user_password.hashed_password) else {
            return Err(Error::PasswordError);
        };

        if Argon2::default().verify_password(credentials.password.as_bytes(), &parsed_hash).is_err() {
            return Err(Error::WrongCredentialsError)
        };

        Ok(Some(user_password))
    }

    async fn get_user(
        &self,
        user_id: &UserId<Self>,
    ) -> Result<Option<Self::User>, Self::Error> {
        let Some(user_password) = UserPassword::get(&self.auth.0, user_id) else {
            return Err(Error::WrongCredentialsError)
        };

        Ok(Some(user_password))
    }
}

pub type AuthSession = axum_login::AuthSession<Backend>;
pub type AuthCredentials = LoginArgs;
