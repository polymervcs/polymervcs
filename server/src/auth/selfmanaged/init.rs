use common::{auth::{validate_password, role::{ROLE_ADMIN_ID, Role}, user::User, validation::{email::Email, password::Password}}, db::user::UserId};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use validator::Validate;

use crate::auth::SelfManaged;

struct Init<S> { state: S }
struct InitIsServerUninitialized<'a> { auth: &'a SelfManaged }
struct InitIsEmailValid<'a> { auth: &'a SelfManaged }
struct InitIsPasswordValid<'a> { auth: &'a SelfManaged, email: Email }
struct InitInitializeServer<'a> { auth: &'a SelfManaged, email: Email, password: Password }
struct InitSendWelcomeEmail<'a> { auth: &'a SelfManaged, email: Email }

impl<'a> Init<InitIsServerUninitialized<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self { 
        Self { state: InitIsServerUninitialized { auth } }
    }
    pub async fn check_server_uninitialized(self) -> Result<Init<InitIsEmailValid<'a>>, anyhow::Error> {
        let Self { state: InitIsServerUninitialized { auth } }  = self;
        let mut auth_db = auth.auth_db.clone();
        if User::all().first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Server already initialized").into());
        }

        Ok(Init::<InitIsEmailValid> { state: InitIsEmailValid { auth } } )
    }
}

impl<'a> Init<InitIsEmailValid<'a>> {
    pub async fn check_email_valid(self, email: &str) -> Result<Init<InitIsPasswordValid<'a>>, anyhow::Error> {
        let Self { state: InitIsEmailValid { auth } }  = self;
        let email = Email { email: email.to_string() };
        if email.validate().is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Email is invalid").into());
        }
        Ok(Init::<InitIsPasswordValid<'a>> { state: InitIsPasswordValid { auth, email } } )
    }
}

impl<'a> Init<InitIsPasswordValid<'a>> {
    pub async fn check_password_valid(self, password: &str) -> Result<Init<InitInitializeServer<'a>>, anyhow::Error> {
        let Self { state: InitIsPasswordValid { auth, email } }  = self;
        let password = Password { password: password.to_string() };
        if password.validate().is_err() || validate_password(&password.password).is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        Ok(Init::<InitInitializeServer<'a>> { state: InitInitializeServer { auth, email, password } } )
    }
}

impl<'a> Init<InitInitializeServer<'a>> {
    pub async fn init_server(self) -> Result<Init<InitSendWelcomeEmail<'a>>, anyhow::Error> {
        let Self { state: InitInitializeServer { auth, email, password } }  = self;
        let mut auth_db = auth.auth_db.clone();
        let admin_role = Role::get_by_id(&mut auth_db, ROLE_ADMIN_ID).await?;
        let now = Timestamp::now();
        let user_id = UserId::new(&now);
        let mut tx = auth_db.transaction().await?;
        {
            toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
                email: email.email.clone(),
                encrypted_password: bcrypt::hash(&password.password, bcrypt::DEFAULT_COST)?,
                created_at: now,
                updated_at: now,
                confirmed_at: Some(now),
                user_role: {
                    user_id,
                    role_id: admin_role.id,
                },
            }).exec(&mut tx).await?;
        }
        tx.commit().await?;
        Ok(Init::<InitSendWelcomeEmail<'a>> { state: InitSendWelcomeEmail { auth, email } } )
    }
}

impl<'a> Init<InitSendWelcomeEmail<'a>> {
    pub async fn send_welcome_email(self) {
        let Self { state: InitSendWelcomeEmail { auth, email } }  = self;
        let Some(mailer) = &auth.mailer else {
            warn!("SMTP is not configured, skipping the welcome email to {}", &email.email);
            return;
        };
        if let Err(err) = mailer.send_init_welcome(&email.email).await {
            error!("Could not send welcome email to {}: {err:?}", &email.email);
        }
    }
}

struct NeedsInit<S> { state: S }
struct NeedsInitNeedsInit<'a> { auth: &'a SelfManaged }

impl<'a> NeedsInit<NeedsInitNeedsInit<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self { 
        Self { state: NeedsInitNeedsInit { auth } }
    }
    pub async fn check(self) -> Result<bool, anyhow::Error> {
        let Self { state: NeedsInitNeedsInit { auth } }  = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(User::all().first().exec(&mut auth_db).await?.is_none())
    }
}

impl SelfManaged {
    pub(crate) async fn init(&self, email: String, password: String) -> Result<(), anyhow::Error> {
        Init::new(self)
            .check_server_uninitialized().await?
            .check_email_valid(&email).await?
            .check_password_valid(&password).await?
            .init_server().await?
            .send_welcome_email().await;
        Ok(())
    }

    pub(crate) async fn needs_init(&self) -> Result<bool, anyhow::Error> {
        let is_server_uninitialized = NeedsInit::<NeedsInitNeedsInit>::new(self);
        Ok(is_server_uninitialized.check().await?)
    }
}