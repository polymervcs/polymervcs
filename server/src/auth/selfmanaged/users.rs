use common::{auth::{INVITE_TOKEN_TTL, invitetoken::InviteToken, permission::PermissionType, role::{Role, RoleId}, user::User, userrole::UserRole, validation::{email::Email}, wire::{newuser::NewUser}}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;
use validator::Validate;

use crate::auth::SelfManaged;

struct GetAllUsers<S> { state: S }
struct GetAllUsersIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllUsersHasPermission<'a> { auth: &'a SelfManaged, user: User }
struct GetAllUsersReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllUsers<GetAllUsersIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllUsersIsAuthenticated { auth } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetAllUsers<GetAllUsersHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllUsersIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetAllUsers { state: GetAllUsersHasPermission { auth, user } })
    }
}

impl<'a> GetAllUsers<GetAllUsersHasPermission<'a>> {
    pub async fn check(self) -> Result<GetAllUsers<GetAllUsersReady<'a>>, anyhow::Error> {
        let Self { state: GetAllUsersHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::UserList].into()).await?;
        Ok(GetAllUsers { state: GetAllUsersReady { auth } })
    }
}

impl<'a> GetAllUsers<GetAllUsersReady<'a>> {
    pub async fn get(self) -> Result<Vec<User>, anyhow::Error> {
        let Self { state: GetAllUsersReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(User::all().exec(&mut auth_db).await?)
    }
}

struct CreateUser<S> { state: S }
struct CreateUserIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CreateUserHasPermission<'a> { auth: &'a SelfManaged, invited_by: User, }
struct CreateUserEmailIsValid<'a> { auth: &'a SelfManaged, invited_by: User, }
struct CreateUserEmailIsAvailable<'a> { auth: &'a SelfManaged, invited_by: User, email: Email }
struct CreateUserRoleExists<'a> { auth: &'a SelfManaged, invited_by: User, email: Email }
struct CreateUserReady<'a> { auth: &'a SelfManaged, invited_by: User, email: Email, role: Role }

impl<'a> CreateUser<CreateUserIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CreateUserIsAuthenticated { auth } }
    }
    pub async fn check(self, access_token: &str) -> Result<CreateUser<CreateUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: CreateUserIsAuthenticated { auth  } } = self;
        let (invited_by, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(CreateUser { state: CreateUserHasPermission { auth, invited_by } })
    }
}

impl<'a> CreateUser<CreateUserHasPermission<'a>> {
    pub async fn check(self) -> Result<CreateUser<CreateUserEmailIsValid<'a>>, anyhow::Error> {
        let Self { state: CreateUserHasPermission { auth, invited_by } } = self;
        auth.check_permission_to(&invited_by.id, &[PermissionType::UserCreate].into()).await?;
        Ok(CreateUser { state: CreateUserEmailIsValid { auth, invited_by } })
    }
}

impl<'a> CreateUser<CreateUserEmailIsValid<'a>> {
    pub fn check(self, email: &'a str) -> Result<CreateUser<CreateUserEmailIsAvailable<'a>>, anyhow::Error> {
        let Self { state: CreateUserEmailIsValid { auth, invited_by } } = self;

        let email = Email { email: email.to_string() };
        if email.validate().is_err() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "A valid email address is required").into());
        }

        Ok(CreateUser { state: CreateUserEmailIsAvailable { auth, invited_by, email } })
    }
}

impl<'a> CreateUser<CreateUserEmailIsAvailable<'a>> {
    pub async fn check(self) -> Result<CreateUser<CreateUserRoleExists<'a>>, anyhow::Error> {
        let Self { state: CreateUserEmailIsAvailable { auth, invited_by, email } } = self;
        let mut auth_db = auth.auth_db.clone();

        if User::filter_by_email(&email.email).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A user with that email address already exists").into());
        }

        Ok(CreateUser { state: CreateUserRoleExists { auth, invited_by, email, } })
    }
}

impl<'a> CreateUser<CreateUserRoleExists<'a>> {
    pub async fn check(self, role_id: &RoleId) -> Result<CreateUser<CreateUserReady<'a>>, anyhow::Error> {
        let Self { state: CreateUserRoleExists { auth, invited_by, email } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "role_id no longer exists").into());
        };

        Ok(CreateUser { state: CreateUserReady { auth, invited_by, email, role } })
    }
}

impl<'a> CreateUser<CreateUserReady<'a>> {
    pub async fn create(self) -> Result<User, anyhow::Error> {
        let Self { state: CreateUserReady { auth, invited_by, email, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let user_id = UserId::new(&now);
        let token = random_alphanumeric(128);

        let mut tx = auth_db.transaction().await?;
        let user: User = {
            let user = toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
                email: email.email.clone(),
                encrypted_password: bcrypt::hash(random_alphanumeric(32), bcrypt::DEFAULT_COST)?,
                created_at: now,
                updated_at: now,
            }).exec(&mut tx).await?;
            toasty::create!(UserRole {
                user_id: user_id.clone(),
                role_id: role.id.clone(),
            }).exec(&mut tx).await?;
            toasty::create!(InviteToken {
                encrypted_token: bcrypt::hash(&token, bcrypt::DEFAULT_COST)?,
                user_id,
                created_at: now,
                expires_at: now + INVITE_TOKEN_TTL,
            }).exec(&mut tx).await?;
            user
        };
        tx.commit().await?;

        if let Err(err) = auth.mailer.send_invite(&user.email, auth.invite_url(&token)?.as_str(), SelfManaged::invite_ttl_days()).await {
            error!("Could not send an invite to {}: {err:?}", user.email);
            auth.purge_user(user.id).await?;
            return Err(HttpError::new(StatusCode::BAD_GATEWAY, "The invite email could not be sent, so the user was not added").into());
        }

        info!("{} invited {}", invited_by.email, user.email);

        Ok(user)
    }
}

struct DeleteUser<S> { state: S }
struct DeleteUserIsAuthenticated<'a> { auth: &'a SelfManaged, user_id: UserId }
struct DeleteUserHasPermission<'a> { auth: &'a SelfManaged, user_id: UserId, deleted_by: User }
struct DeleteUserIsNotSelf<'a> { auth: &'a SelfManaged, user_id: UserId, deleted_by: User }
struct DeleteUserUserExists<'a> { auth: &'a SelfManaged, user_id: UserId, deleted_by: User }
struct DeleteUserReady<'a> { auth: &'a SelfManaged, deleted_by: User, user: User }

impl<'a> DeleteUser<DeleteUserIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, user_id: UserId) -> Self {
        Self { state: DeleteUserIsAuthenticated { auth, user_id } }
    }
    pub async fn check(self, access_token: &str) -> Result<DeleteUser<DeleteUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: DeleteUserIsAuthenticated { auth, user_id } } = self;
        let (deleted_by, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(DeleteUser { state: DeleteUserHasPermission { auth, user_id, deleted_by } })
    }
}

impl<'a> DeleteUser<DeleteUserHasPermission<'a>> {
    pub async fn check(self) -> Result<DeleteUser<DeleteUserIsNotSelf<'a>>, anyhow::Error> {
        let Self { state: DeleteUserHasPermission { auth, user_id, deleted_by } } = self;
        auth.check_permission_to(&deleted_by.id, &[PermissionType::UserDelete].into()).await?;
        Ok(DeleteUser { state: DeleteUserIsNotSelf { auth, user_id, deleted_by } })
    }
}

impl<'a> DeleteUser<DeleteUserIsNotSelf<'a>> {
    pub async fn check(self) -> Result<DeleteUser<DeleteUserUserExists<'a>>, anyhow::Error> {
        let Self { state: DeleteUserIsNotSelf { auth, user_id, deleted_by } } = self;

        if deleted_by.id == user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot remove your own account").into());
        }

        Ok(DeleteUser { state: DeleteUserUserExists { auth, user_id, deleted_by } })
    }
}

impl<'a> DeleteUser<DeleteUserUserExists<'a>> {
    pub async fn check(self) -> Result<DeleteUser<DeleteUserReady<'a>>, anyhow::Error> {
        let Self { state: DeleteUserUserExists { auth, user_id, deleted_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        Ok(DeleteUser { state: DeleteUserReady { auth, deleted_by, user } })
    }
}

impl<'a> DeleteUser<DeleteUserReady<'a>> {
    pub async fn delete(self) -> Result<(), anyhow::Error> {
        let Self { state: DeleteUserReady { auth, deleted_by, user } } = self;

        auth.purge_user(user.id).await?;

        info!("{} removed user {}", deleted_by.email, user.email);

        Ok(())
    }
}

impl SelfManaged {
    pub(crate) async fn get_all_users(&self, access_token: &str) -> Result<Vec<User>, anyhow::Error> {
        let is_authenticated = GetAllUsers::<GetAllUsersIsAuthenticated>::new(self);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }

    pub(crate) async fn create_user(&self, access_token: &str, new_user: NewUser) -> Result<User, anyhow::Error> {
        let is_authenticated = CreateUser::<CreateUserIsAuthenticated>::new(self);
        let has_permission = is_authenticated.check(access_token).await?;
        let is_valid = has_permission.check().await?;
        let email_is_available = is_valid.check(&new_user.email)?;
        let role_exists = email_is_available.check().await?;
        let ready = role_exists.check(&new_user.role_id).await?;
        ready.create().await
    }

    pub(crate) async fn delete_user(&self, access_token: &str, user_id: UserId) -> Result<(), anyhow::Error> {
        let is_authenticated = DeleteUser::<DeleteUserIsAuthenticated>::new(self, user_id);
        let has_permission = is_authenticated.check(access_token).await?;
        let is_not_self = has_permission.check().await?;
        let user_exists = is_not_self.check().await?;
        let ready = user_exists.check().await?;
        ready.delete().await
    }
}
