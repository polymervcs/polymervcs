use std::marker::PhantomData;

use common::{auth::{IAuth, role::{ROLE_ADMIN_ID, Role}, signin::Signin, user::User, userrole::UserRole, validate_password}, db::user::UserId};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;

use crate::{auth::SelfManaged, mailer::Mailer};

struct Init<S> { state: S }
struct InitIsServerUninitialized<'a> { auth: &'a SelfManaged }
struct InitIsPasswordValid<'a> { auth: &'a SelfManaged }
struct InitInitializeServer<'a> { auth: &'a SelfManaged }
struct InitSendWelcomeEmail<'a> { auth: &'a SelfManaged }

impl<'a> Init<InitIsServerUninitialized<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self { 
        Self { state: InitIsServerUninitialized { auth } }
    }
    pub async fn check(self) -> Result<Init<InitIsPasswordValid<'a>>, anyhow::Error> {
        let Self { state: InitIsServerUninitialized { auth } }  = self;
        let mut auth_db = auth.auth_db.clone();
        if User::all().first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Server already initialized").into());
        }

        Ok(Init::<InitIsPasswordValid> { state: InitIsPasswordValid { auth } } )
    }
}

impl<'a> Init<InitIsPasswordValid<'a>> {
    pub async fn check(self, password: &str) -> Result<Init<InitInitializeServer<'a>>, anyhow::Error> {
        let Self { state: InitIsPasswordValid { auth } }  = self;
        if let Err(_) = validate_password(password) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        Ok(Init::<InitInitializeServer<'a>> { state: InitInitializeServer { auth } } )
    }
}

impl<'a> Init<InitInitializeServer<'a>> {
    pub async fn init(self, signin: &Signin) -> Result<Init<InitSendWelcomeEmail<'a>>, anyhow::Error> {
        let Self { state: InitInitializeServer { auth } }  = self;
        let mut auth_db = auth.auth_db.clone();
        let admin_role = Role::get_by_id(&mut auth_db, ROLE_ADMIN_ID).await?;
        let now = Timestamp::now();
        let user_id = UserId::new(&now);
        let mut tx = auth_db.transaction().await?;
        {
            toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
                email: signin.email.clone(),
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
        Ok(Init::<InitSendWelcomeEmail<'a>> { state: InitSendWelcomeEmail { auth } } )
    }
}

impl<'a> Init<InitSendWelcomeEmail<'a>> {
    pub async fn send(self, email: &str) {
        let Self { state: InitSendWelcomeEmail { auth } }  = self;
        if let Err(err) = auth.mailer.send_init_welcome(email).await {
            error!("Could not send welcome email to {}: {err:?}", email);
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
        let is_password_valid = is_server_uninitialized.check().await?;
        let initialize_server = is_password_valid.check(&signin.password).await?;
        let send_welcome_email = initialize_server.init(&signin).await?;
        send_welcome_email.send(&signin.email).await;
        Ok(())
    }

    pub(crate) async fn needs_init(&self) -> Result<bool, anyhow::Error> {
        let is_server_uninitialized = NeedsInit::<NeedsInitNeedsInit>::new(self);
        Ok(is_server_uninitialized.check().await?)
    }
}