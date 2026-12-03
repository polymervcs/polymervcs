use common::auth::{loginsession::LoginSession, user::User, validate_password};
use dioxus::{fullstack::{HttpError, headers::{Authorization, authorization::Bearer}}, prelude::*};

use crate::auth::SelfManaged;

struct ChangePassword<S> { state: S }
struct ChangePasswordIsAuthenticated<'a> { auth: &'a SelfManaged }
struct ChangePasswordCurrentIsCorrect<'a> { auth: &'a SelfManaged, user: User }
struct ChangePasswordNewIsValid<'a> { auth: &'a SelfManaged, user: User }
struct ChangePasswordReady<'a> { auth: &'a SelfManaged, user: User, new_password: String }

impl<'a> ChangePassword<ChangePasswordIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: ChangePasswordIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<ChangePassword<ChangePasswordCurrentIsCorrect<'a>>, anyhow::Error> {
        let Self { state: ChangePasswordIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(ChangePassword { state: ChangePasswordCurrentIsCorrect { auth, user } })
    }
}

impl<'a> ChangePassword<ChangePasswordCurrentIsCorrect<'a>> {
    // A stolen access token alone shouldn't be enough to lock the real user out
    pub fn check_current_password_is_correct(self, current_password: &str) -> Result<ChangePassword<ChangePasswordNewIsValid<'a>>, anyhow::Error> {
        let Self { state: ChangePasswordCurrentIsCorrect { auth, user } } = self;

        // Not 401, which the UI takes to mean the session has ended
        if !bcrypt::verify(current_password, &user.encrypted_password)? {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Your current password is incorrect").into());
        }

        Ok(ChangePassword { state: ChangePasswordNewIsValid { auth, user } })
    }
}

impl<'a> ChangePassword<ChangePasswordNewIsValid<'a>> {
    pub fn check_new_password_is_valid(self, current_password: &str, new_password: &str) -> Result<ChangePassword<ChangePasswordReady<'a>>, anyhow::Error> {
        let Self { state: ChangePasswordNewIsValid { auth, user } } = self;

        if validate_password(new_password).is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        if current_password == new_password {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Your new password must be different from your current one").into());
        }

        Ok(ChangePassword { state: ChangePasswordReady { auth, user, new_password: new_password.to_string() } })
    }
}

impl<'a> ChangePassword<ChangePasswordReady<'a>> {
    pub async fn change_password(self) -> Result<User, anyhow::Error> {
        let Self { state: ChangePasswordReady { auth, user, new_password } } = self;

        auth.set_password_and_sign_out_everywhere(user.id, &new_password).await?;

        info!("{} changed their password", user.email);

        Ok(user)
    }
}

impl SelfManaged {
    // Every session is ended, including the one that made the change, so a fresh one is handed back
    pub(crate) async fn change_password(&self, bearer: &Authorization<Bearer>, current_password: String, new_password: String) -> Result<LoginSession, anyhow::Error> {
        let user = ChangePassword::new(self)
            .check_is_authenticated(bearer).await?
            .check_current_password_is_correct(&current_password)?
            .check_new_password_is_valid(&current_password, &new_password)?
            .change_password().await?;

        self.signin(user.email, new_password).await
    }
}
