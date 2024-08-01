use std::path::PathBuf;

use argon2::{Argon2, PasswordHash, PasswordVerifier};
use axum::async_trait;
use axum_login::{AuthnBackend, UserId};
use common::{client::login::LoginArgs, db::{user::User, wrapper::DatabaseWrapper}};
use thiserror::Error;

use crate::AuthWrapper;

use super::userpasswords::UserPassword;

#[derive(Clone)]
pub struct Backend {
    pub auth: AuthWrapper,
    pub db: DatabaseWrapper,
    pub blob_path: PathBuf,
}

impl Backend {
    pub fn new(auth: AuthWrapper, db: DatabaseWrapper, blob_path: PathBuf) -> Self {
        Self { auth, db, blob_path }
    }
}

#[derive(Debug, Error)]
pub enum AuthnBackendError{
    #[error("Password Parsing")]
    PasswordParsing,
    #[error("User Credentials")]
    UserCredentials
}

#[async_trait]
impl AuthnBackend for Backend {
    type User = UserPassword;
    type Credentials = LoginArgs;
    type Error = AuthnBackendError;

    async fn authenticate(
        &self,
        credentials: Self::Credentials,
    ) -> Result<Option<Self::User>, Self::Error> {
        let Ok(Some(user)) = User::get(&self.db.0, &credentials.email) else {
            return Ok(None)
        };

        let Some(user_password) = UserPassword::get(&self.auth.0, &user.user_id) else {
            return Ok(None)
        };

        let Ok(parsed_hash) = PasswordHash::new(&user_password.hashed_password) else {
            return Err(AuthnBackendError::PasswordParsing);
        };

        if Argon2::default().verify_password(credentials.password.as_bytes(), &parsed_hash).is_err() {
            return Ok(None)
        };

        Ok(Some(user_password))
    }

    async fn get_user(
        &self,
        user_id: &UserId<Self>,
    ) -> Result<Option<Self::User>, Self::Error> {
        let Some(user_password) = UserPassword::get(&self.auth.0, user_id) else {
            return Err(AuthnBackendError::UserCredentials)
        };

        Ok(Some(user_password))
    }
}

pub type AuthSession = axum_login::AuthSession<Backend>;
pub type AuthCredentials = LoginArgs;
