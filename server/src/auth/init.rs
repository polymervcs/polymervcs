use std::marker::PhantomData;

use common::{auth::{role::{ROLE_ADMIN_ID, Role}, signin::Signin, user::User, userrole::UserRole, validate_password}, db::user::UserId};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;

use crate::{auth::Auth, mailer::Mailer};

struct Init<S> { state: S }
struct InitIsSelfManaged<'a> { auth: &'a Auth }
struct InitIsServerUninitialized<'a> { auth_db: toasty::Db, mailer: &'a Mailer }
struct InitIsPasswordValid<'a> { auth_db: toasty::Db, mailer: &'a Mailer }
struct InitInitializeServer<'a> { auth_db: toasty::Db, mailer: &'a Mailer }
struct InitSendWelcomeEmail<'a> { mailer: &'a Mailer }

impl<'a> Init<InitIsSelfManaged<'a>> {
    pub fn new(auth: &'a Auth) -> Self { 
        Self { state: InitIsSelfManaged { auth } }
    }
    pub async fn check(self) -> Result<Init<InitIsServerUninitialized<'a>>, anyhow::Error> {
        let Self { state: InitIsSelfManaged { auth } }  = self;
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer, base_url: _ } = auth else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };
        Ok(Init::<InitIsServerUninitialized<'a>> { state: InitIsServerUninitialized { auth_db: auth_db.clone(), mailer } })
    }
}

impl<'a> Init<InitIsServerUninitialized<'a>> {
    pub async fn check(self) -> Result<Init<InitIsPasswordValid<'a>>, anyhow::Error> {
        let Self { state: InitIsServerUninitialized { mut auth_db, mailer } }  = self;
        if User::all().first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Server already initialized").into());
        }

        Ok(Init::<InitIsPasswordValid> { state: InitIsPasswordValid { auth_db, mailer } } )
    }
}

impl<'a> Init<InitIsPasswordValid<'a>> {
    pub async fn check(self, password: &str) -> Result<Init<InitInitializeServer<'a>>, anyhow::Error> {
        let Self { state: InitIsPasswordValid { auth_db, mailer } }  = self;
        if let Err(_) = validate_password(password) {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Password is too weak").into());
        }

        Ok(Init::<InitInitializeServer<'a>> { state: InitInitializeServer { auth_db, mailer } } )
    }
}

impl<'a> Init<InitInitializeServer<'a>> {
    pub async fn init(self, signin: &Signin) -> Result<Init<InitSendWelcomeEmail<'a>>, anyhow::Error> {
        let Self { state: InitInitializeServer { mut auth_db, mailer } }  = self;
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
        Ok(Init::<InitSendWelcomeEmail<'a>> { state: InitSendWelcomeEmail { mailer } } )
    }
}

impl<'a> Init<InitSendWelcomeEmail<'a>> {
    pub async fn send(self, email: &str) {
        let Self { state: InitSendWelcomeEmail { mailer } }  = self;
        if let Err(err) = mailer.send_init_welcome(email).await {
            error!("Could not send welcome email to {}: {err:?}", email);
        }
    }
}

struct NeedsInit<S> { state: S }
struct NeedsInitIsSelfManaged<'a> { auth: &'a Auth }
struct NeedsInitNeedsInit { auth_db: toasty::Db }

impl<'a> NeedsInit<NeedsInitIsSelfManaged<'a>> {
    pub fn new(auth: &'a Auth) -> Self { 
        Self { state: NeedsInitIsSelfManaged { auth } }
    }
    pub async fn check(self) -> Result<NeedsInit<NeedsInitNeedsInit>, anyhow::Error> {
        let Self { state: NeedsInitIsSelfManaged { auth } }  = self;
        let Auth::SelfManaged { dec: _, enc: _, auth_db, dummy_hash: _, mailer: _, base_url: _ } = auth else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };
        Ok(NeedsInit::<NeedsInitNeedsInit> { state: NeedsInitNeedsInit { auth_db: auth_db.clone() } })
    }
}

impl NeedsInit<NeedsInitNeedsInit> {
    pub async fn check(self) -> Result<bool, anyhow::Error> {
        let Self { state: NeedsInitNeedsInit { mut auth_db } }  = self;
        Ok(User::all().first().exec(&mut auth_db).await?.is_none())
    }
}

impl Auth {
    pub(crate) async fn init(&self, signin: Signin) -> Result<(), anyhow::Error> {
        let is_self_managed = Init::<InitIsSelfManaged>::new(&self);
        let is_server_uninitialized = is_self_managed.check().await?;
        let is_password_valid = is_server_uninitialized.check().await?;
        let initialize_server = is_password_valid.check(&signin.password).await?;
        let send_welcome_email = initialize_server.init(&signin).await?;
        send_welcome_email.send(&signin.email).await;
        Ok(())
    }

    pub(crate) async fn needs_init(&self) -> Result<bool, anyhow::Error> {
        let is_self_managed = NeedsInit::<NeedsInitIsSelfManaged>::new(&self);
        let is_server_uninitialized = is_self_managed.check().await?;
        Ok(is_server_uninitialized.check().await?)
    }
}