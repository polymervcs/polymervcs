use common::{auth::{caller::Caller, INVITE_TOKEN_TTL, invite::Invite, invitetoken::InviteToken, permission::PermissionType, role::{Role, RoleId}, user::User, userrole::UserRole, validation::email::Email}, db::user::UserId, random_alphanumeric};
use dioxus::{fullstack::{HttpError, headers::{Authorization, authorization::Bearer}}, prelude::*};
use jiff::Timestamp;

use crate::{
    auth::SelfManaged,
    events::{details::{userinvited::UserInvited, userrolechanged::UserRoleChanged}, event::Event, eventdetails::EventDetails, operation::Operation},
};

struct GetAllUsers<S> { state: S }
struct GetAllUsersIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllUsersHasPermission<'a> { auth: &'a SelfManaged, user: Caller }
struct GetAllUsersReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllUsers<GetAllUsersIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllUsersIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetAllUsers<GetAllUsersHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllUsersIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(GetAllUsers { state: GetAllUsersHasPermission { auth, user } })
    }
}

impl<'a> GetAllUsers<GetAllUsersHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetAllUsers<GetAllUsersReady<'a>>, anyhow::Error> {
        let Self { state: GetAllUsersHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetAllUsers, &[PermissionType::UserList].into()).await?;
        Ok(GetAllUsers { state: GetAllUsersReady { auth } })
    }
}

impl<'a> GetAllUsers<GetAllUsersReady<'a>> {
    pub async fn get_all_users(self) -> Result<Vec<User>, anyhow::Error> {
        let Self { state: GetAllUsersReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(User::all().exec(&mut auth_db).await?)
    }
}

struct CreateUser<S> { state: S }
struct CreateUserIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CreateUserHasPermission<'a> { auth: &'a SelfManaged, invited_by: Caller, }
struct CreateUserEmailIsValid<'a> { auth: &'a SelfManaged, invited_by: Caller, }
struct CreateUserEmailIsAvailable<'a> { auth: &'a SelfManaged, invited_by: Caller, email: Email }
struct CreateUserRoleExists<'a> { auth: &'a SelfManaged, invited_by: Caller, email: Email }
struct CreateUserReady<'a> { auth: &'a SelfManaged, invited_by: Caller, email: Email, role: Role }

impl<'a> CreateUser<CreateUserIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CreateUserIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateUser<CreateUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: CreateUserIsAuthenticated { auth  } } = self;
        let invited_by = auth.authenticate(bearer).await?;
        Ok(CreateUser { state: CreateUserHasPermission { auth, invited_by } })
    }
}

impl<'a> CreateUser<CreateUserHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<CreateUser<CreateUserEmailIsValid<'a>>, anyhow::Error> {
        let Self { state: CreateUserHasPermission { auth, invited_by } } = self;
        auth.check_permission_to(&invited_by.id, Operation::CreateUser, &[PermissionType::UserCreate].into()).await?;
        Ok(CreateUser { state: CreateUserEmailIsValid { auth, invited_by } })
    }
}

impl<'a> CreateUser<CreateUserEmailIsValid<'a>> {
    pub fn check_is_email_valid(self, email: &'a str) -> Result<CreateUser<CreateUserEmailIsAvailable<'a>>, anyhow::Error> {
        let Self { state: CreateUserEmailIsValid { auth, invited_by } } = self;

        let email = Email::new(email).map_err(|_| HttpError::new(StatusCode::BAD_REQUEST, "A valid email address is required"))?;

        Ok(CreateUser { state: CreateUserEmailIsAvailable { auth, invited_by, email } })
    }
}

impl<'a> CreateUser<CreateUserEmailIsAvailable<'a>> {
    pub async fn check_email_is_available(self) -> Result<CreateUser<CreateUserRoleExists<'a>>, anyhow::Error> {
        let Self { state: CreateUserEmailIsAvailable { auth, invited_by, email } } = self;
        let mut auth_db = auth.auth_db.clone();

        if User::filter_by_email(email.as_str()).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A user with that email address already exists").into());
        }

        Ok(CreateUser { state: CreateUserRoleExists { auth, invited_by, email, } })
    }
}

impl<'a> CreateUser<CreateUserRoleExists<'a>> {
    pub async fn check_role_exists(self, role_id: &RoleId) -> Result<CreateUser<CreateUserReady<'a>>, anyhow::Error> {
        let Self { state: CreateUserRoleExists { auth, invited_by, email } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "role_id no longer exists").into());
        };

        Ok(CreateUser { state: CreateUserReady { auth, invited_by, email, role } })
    }
}

impl<'a> CreateUser<CreateUserReady<'a>> {
    pub async fn create_user(self) -> Result<Invite, anyhow::Error> {
        let Self { state: CreateUserReady { auth, invited_by, email, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let user_id = UserId::new(&now);
        let token = SelfManaged::new_link_token();

        let mut tx = auth_db.transaction().await?;
        let user: User = {
            let user = toasty::create!(User {
                id: user_id.clone(),
                aud: "authenticated",
                email: email.to_string(),
                encrypted_password: bcrypt::hash(random_alphanumeric(32), bcrypt::DEFAULT_COST)?,
                created_at: now,
                updated_at: now,
                user_role: {
                    user_id: user_id.clone(),
                    role_id: role.id,
                },
            }).exec(&mut tx).await?;
            toasty::create!(InviteToken {
                encrypted_token: SelfManaged::hash_link_token(&token),
                user_id,
                created_at: now,
                expires_at: now + INVITE_TOKEN_TTL,
            }).exec(&mut tx).await?;
            user
        };
        let event = Event::new(None, Some(invited_by.id), EventDetails::UserInvited(UserInvited { target_user_id: user.id, role: role.into() }));
        tx.commit().await?;
        auth.events.publish(event);

        let delivery = auth.deliver_invite(&user, &token).await?;

        info!("{} invited {}", invited_by.name, user.email);

        Ok(Invite { user, delivery })
    }
}

struct DeleteUser<S> { state: S }
struct DeleteUserIsAuthenticated<'a> { auth: &'a SelfManaged, user_id: UserId }
struct DeleteUserHasPermission<'a> { auth: &'a SelfManaged, user_id: UserId, deleted_by: Caller }
struct DeleteUserIsNotSelf<'a> { auth: &'a SelfManaged, user_id: UserId, deleted_by: Caller }
struct DeleteUserUserExists<'a> { auth: &'a SelfManaged, user_id: UserId, deleted_by: Caller }
struct DeleteUserReady<'a> { auth: &'a SelfManaged, deleted_by: Caller, user: User }

impl<'a> DeleteUser<DeleteUserIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, user_id: UserId) -> Self {
        Self { state: DeleteUserIsAuthenticated { auth, user_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DeleteUser<DeleteUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: DeleteUserIsAuthenticated { auth, user_id } } = self;
        let deleted_by = auth.authenticate(bearer).await?;
        Ok(DeleteUser { state: DeleteUserHasPermission { auth, user_id, deleted_by } })
    }
}

impl<'a> DeleteUser<DeleteUserHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<DeleteUser<DeleteUserIsNotSelf<'a>>, anyhow::Error> {
        let Self { state: DeleteUserHasPermission { auth, user_id, deleted_by } } = self;
        auth.check_permission_to(&deleted_by.id, Operation::DeleteUser, &[PermissionType::UserDelete].into()).await?;
        Ok(DeleteUser { state: DeleteUserIsNotSelf { auth, user_id, deleted_by } })
    }
}

impl<'a> DeleteUser<DeleteUserIsNotSelf<'a>> {
    pub async fn check_is_not_self(self) -> Result<DeleteUser<DeleteUserUserExists<'a>>, anyhow::Error> {
        let Self { state: DeleteUserIsNotSelf { auth, user_id, deleted_by } } = self;

        if deleted_by.id == user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot remove your own account").into());
        }

        Ok(DeleteUser { state: DeleteUserUserExists { auth, user_id, deleted_by } })
    }
}

impl<'a> DeleteUser<DeleteUserUserExists<'a>> {
    pub async fn check_user_exists(self) -> Result<DeleteUser<DeleteUserReady<'a>>, anyhow::Error> {
        let Self { state: DeleteUserUserExists { auth, user_id, deleted_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        Ok(DeleteUser { state: DeleteUserReady { auth, deleted_by, user } })
    }
}

impl<'a> DeleteUser<DeleteUserReady<'a>> {
    pub async fn delete_user(self) -> Result<(), anyhow::Error> {
        let Self { state: DeleteUserReady { auth, deleted_by, user } } = self;

        auth.purge_user(user.id, deleted_by.id).await?;

        info!("{} removed user {}", deleted_by.name, user.email);

        Ok(())
    }
}

struct SetUserRole<S> { state: S }
struct SetUserRoleIsAuthenticated<'a> { auth: &'a SelfManaged, user_id: UserId, role_id: RoleId }
struct SetUserRoleHasPermission<'a> { auth: &'a SelfManaged, user_id: UserId, role_id: RoleId, edited_by: Caller }
struct SetUserRoleIsNotSelf<'a> { auth: &'a SelfManaged, user_id: UserId, role_id: RoleId, edited_by: Caller }
struct SetUserRoleUserExists<'a> { auth: &'a SelfManaged, user_id: UserId, role_id: RoleId, edited_by: Caller }
struct SetUserRoleRoleExists<'a> { auth: &'a SelfManaged, role_id: RoleId, edited_by: Caller, user: User, old_role: Role }
struct SetUserRoleOutranks<'a> { auth: &'a SelfManaged, edited_by: Caller, user: User, old_role: Role, new_role: Role }
struct SetUserRoleKeepsAnAdmin<'a> { auth: &'a SelfManaged, edited_by: Caller, user: User, old_role: Role, new_role: Role }
struct SetUserRoleReady<'a> { auth: &'a SelfManaged, edited_by: Caller, user: User, old_role: Role, new_role: Role }

impl<'a> SetUserRole<SetUserRoleIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, user_id: UserId, role_id: RoleId) -> Self {
        Self { state: SetUserRoleIsAuthenticated { auth, user_id, role_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<SetUserRole<SetUserRoleHasPermission<'a>>, anyhow::Error> {
        let Self { state: SetUserRoleIsAuthenticated { auth, user_id, role_id } } = self;
        let edited_by = auth.authenticate(bearer).await?;
        Ok(SetUserRole { state: SetUserRoleHasPermission { auth, user_id, role_id, edited_by } })
    }
}

impl<'a> SetUserRole<SetUserRoleHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<SetUserRole<SetUserRoleIsNotSelf<'a>>, anyhow::Error> {
        let Self { state: SetUserRoleHasPermission { auth, user_id, role_id, edited_by } } = self;
        auth.check_permission_to(&edited_by.id, Operation::SetUserRole, &[PermissionType::UserEditRole].into()).await?;
        Ok(SetUserRole { state: SetUserRoleIsNotSelf { auth, user_id, role_id, edited_by } })
    }
}

impl<'a> SetUserRole<SetUserRoleIsNotSelf<'a>> {
    pub fn check_is_not_self(self) -> Result<SetUserRole<SetUserRoleUserExists<'a>>, anyhow::Error> {
        let Self { state: SetUserRoleIsNotSelf { auth, user_id, role_id, edited_by } } = self;

        if edited_by.id == user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot change your own role").into());
        }

        Ok(SetUserRole { state: SetUserRoleUserExists { auth, user_id, role_id, edited_by } })
    }
}

impl<'a> SetUserRole<SetUserRoleUserExists<'a>> {
    pub async fn check_user_exists(self) -> Result<SetUserRole<SetUserRoleRoleExists<'a>>, anyhow::Error> {
        let Self { state: SetUserRoleUserExists { auth, user_id, role_id, edited_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(user) = User::filter_by_id(user_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };
        let Some(old_role) = User::filter_by_id(user_id).role().first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That user no longer exists").into());
        };

        Ok(SetUserRole { state: SetUserRoleRoleExists { auth, role_id, edited_by, user, old_role } })
    }
}

impl<'a> SetUserRole<SetUserRoleRoleExists<'a>> {
    pub async fn check_role_exists(self) -> Result<SetUserRole<SetUserRoleOutranks<'a>>, anyhow::Error> {
        let Self { state: SetUserRoleRoleExists { auth, role_id, edited_by, user, old_role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(new_role) = Role::filter_by_id(&role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        Ok(SetUserRole { state: SetUserRoleOutranks { auth, edited_by, user, old_role, new_role } })
    }
}

impl<'a> SetUserRole<SetUserRoleOutranks<'a>> {
    // Like password resets, only allow it when neither role can do anything the editor can't already do.
    pub async fn check_outranks_roles(self) -> Result<SetUserRole<SetUserRoleKeepsAnAdmin<'a>>, anyhow::Error> {
        let Self { state: SetUserRoleOutranks { auth, edited_by, user, old_role, new_role } } = self;

        auth.check_has_permissions_of_role(&edited_by.id, Operation::SetUserRole, &old_role.id, "You cannot change the role of a user with permissions you do not have").await?;
        auth.check_has_permissions_of_role(&edited_by.id, Operation::SetUserRole, &new_role.id, "You cannot give a user a role with permissions you do not have").await?;

        Ok(SetUserRole { state: SetUserRoleKeepsAnAdmin { auth, edited_by, user, old_role, new_role } })
    }
}

impl<'a> SetUserRole<SetUserRoleKeepsAnAdmin<'a>> {
    pub async fn check_keeps_an_admin(self) -> Result<SetUserRole<SetUserRoleReady<'a>>, anyhow::Error> {
        let Self { state: SetUserRoleKeepsAnAdmin { auth, edited_by, user, old_role, new_role } } = self;
        let mut auth_db = auth.auth_db.clone();

        if old_role.id == RoleId::ADMIN && new_role.id != RoleId::ADMIN {
            // Invited admins don't count, since they may never accept
            let other_admins = UserRole::filter_by_role_id(RoleId::ADMIN)
                .select(UserRole::fields().user())
                .exec(&mut auth_db).await?
                .into_iter()
                .filter(|admin| admin.id != user.id && admin.confirmed_at.is_some())
                .count();

            if other_admins == 0 {
                return Err(HttpError::new(StatusCode::CONFLICT, "The server needs at least one active admin").into());
            }
        }

        Ok(SetUserRole { state: SetUserRoleReady { auth, edited_by, user, old_role, new_role } })
    }
}

impl<'a> SetUserRole<SetUserRoleReady<'a>> {
    pub async fn set_user_role(self) -> Result<Role, anyhow::Error> {
        let Self { state: SetUserRoleReady { auth, edited_by, user, old_role, new_role } } = self;
        let mut auth_db = auth.auth_db.clone();

        if old_role.id == new_role.id {
            return Ok(new_role);
        }

        // Updated in place, since deleting the UserRole would cascade to the user it belongs to
        toasty::update!(UserRole::filter_by_user_id(user.id) { role_id: new_role.id })
            .exec(&mut auth_db).await?;
        auth.events.publish(Event::new(None, Some(edited_by.id), EventDetails::UserRoleChanged(UserRoleChanged {
            target_user_id: user.id,
            role: new_role.clone().into(),
            old_role: old_role.clone().into(),
        })));

        info!("{} moved {} from the {} role to {}", edited_by.name, user.email, old_role.name, new_role.name);

        Ok(new_role)
    }
}

impl SelfManaged {
    pub(crate) async fn get_all_users(&self, bearer: &Authorization<Bearer>) -> Result<Vec<User>, anyhow::Error> {
        GetAllUsers::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_all_users().await
    }

    pub(crate) async fn create_user(&self, bearer: &Authorization<Bearer>, email: String, role_id: RoleId) -> Result<Invite, anyhow::Error> {
        CreateUser::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_is_email_valid(&email)?
            .check_email_is_available().await?
            .check_role_exists(&role_id).await?
            .create_user().await
    }

    pub(crate) async fn delete_user(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<(), anyhow::Error> {
        DeleteUser::new(self, user_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_is_not_self().await?
            .check_user_exists().await?
            .delete_user().await
    }

    pub(crate) async fn set_user_role(&self, bearer: &Authorization<Bearer>, user_id: UserId, role_id: RoleId) -> Result<Role, anyhow::Error> {
        SetUserRole::new(self, user_id, role_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_is_not_self()?
            .check_user_exists().await?
            .check_role_exists().await?
            .check_outranks_roles().await?
            .check_keeps_an_admin().await?
            .set_user_role().await
    }
}
