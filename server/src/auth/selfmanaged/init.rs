use common::{auth::{role::{ROLE_ADMIN_ID, Role}, user::User, validation::{email::Email, password::Password}, wire::{signin::Signin}}, db::user::UserId};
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
    pub async fn check(self) -> Result<Init<InitIsEmailValid<'a>>, anyhow::Error> {
        let Self { state: InitIsServerUninitialized { auth } }  = self;
        let mut auth_db = auth.auth_db.clone();
        if User::all().first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Server already initialized").into());
        }

        Ok(Init::<InitIsEmailValid> { state: InitIsEmailValid { auth } } )
    }
}

impl<'a> Init<InitIsEmailValid<'a>> {
    pub async fn check(self, email: &str) -> Result<Init<InitIsPasswordValid<'a>>, anyhow::Error> {
        let Self { state: InitIsEmailValid { auth } }  = self;
        let email = Email { email: email.to_string() };
        if email.validate().is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Email is invalid").into());
        }
        Ok(Init::<InitIsPasswordValid<'a>> { state: InitIsPasswordValid { auth, email } } )
    }
}

impl<'a> Init<InitIsPasswordValid<'a>> {
    pub async fn check(self, password: &str) -> Result<Init<InitInitializeServer<'a>>, anyhow::Error> {
        let Self { state: InitIsPasswordValid { auth, email } }  = self;
        let password = Password { password: password.to_string() };
        if password.validate().is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        Ok(Init::<InitInitializeServer<'a>> { state: InitInitializeServer { auth, email, password } } )
    }
}

impl<'a> Init<InitInitializeServer<'a>> {
    pub async fn init(self) -> Result<Init<InitSendWelcomeEmail<'a>>, anyhow::Error> {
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
    pub async fn send(self) {
        let Self { state: InitSendWelcomeEmail { auth, email } }  = self;
        if let Err(err) = auth.mailer.send_init_welcome(&email.email).await {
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
    pub(crate) async fn init(&self, signin: Signin) -> Result<(), anyhow::Error> {
        let is_server_uninitialized = Init::<InitIsServerUninitialized>::new(self);
        let is_email_valid = is_server_uninitialized.check().await?;
        let is_password_valid = is_email_valid.check(&signin.email).await?;
        let initialize_server = is_password_valid.check(&signin.password).await?;
        let send_welcome_email = initialize_server.init().await?;
        //send_welcome_email.send(&signin.email).await;
        Ok(())
    }

    pub(crate) async fn needs_init(&self) -> Result<bool, anyhow::Error> {
        let is_server_uninitialized = NeedsInit::<NeedsInitNeedsInit>::new(self);
        Ok(is_server_uninitialized.check().await?)
    }
}