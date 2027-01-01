use common::{auth::{caller::Caller, permission::PermissionType, role::{Role, RoleId}, servicetoken::ServiceToken, serviceuser::ServiceUser, validation::servicename::ServiceName}, db::user::UserId};
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use jiff::Timestamp;

use crate::{
    auth::SelfManaged,
    events::{details::{serviceusercreated::ServiceUserCreated, serviceuserdeleted::ServiceUserDeleted, serviceuserrolechanged::ServiceUserRoleChanged}, event::Event, eventdetails::EventDetails, operation::Operation},
};

struct GetAllServiceUsers<S> { state: S }
struct GetAllServiceUsersIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllServiceUsersHasPermission<'a> { auth: &'a SelfManaged, user: Caller }
struct GetAllServiceUsersReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllServiceUsers<GetAllServiceUsersIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllServiceUsersIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetAllServiceUsers<GetAllServiceUsersHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllServiceUsersIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(GetAllServiceUsers { state: GetAllServiceUsersHasPermission { auth, user } })
    }
}

impl<'a> GetAllServiceUsers<GetAllServiceUsersHasPermission<'a>> {
    // As listing users does, since clients list both to show who made a commit or has a lock
    pub async fn check_has_permission_to(self) -> Result<GetAllServiceUsers<GetAllServiceUsersReady<'a>>, anyhow::Error> {
        let Self { state: GetAllServiceUsersHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetAllServiceUsers, &[PermissionType::UserList].into()).await?;
        Ok(GetAllServiceUsers { state: GetAllServiceUsersReady { auth } })
    }
}

impl<'a> GetAllServiceUsers<GetAllServiceUsersReady<'a>> {
    pub async fn get_all_service_users(self) -> Result<Vec<ServiceUser>, anyhow::Error> {
        let Self { state: GetAllServiceUsersReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        let mut service_users = ServiceUser::all().exec(&mut auth_db).await?;
        service_users.sort_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
        Ok(service_users)
    }
}

struct CreateServiceUser<S> { state: S }
struct CreateServiceUserIsAuthenticated<'a> { auth: &'a SelfManaged, name: String }
struct CreateServiceUserHasPermission<'a> { auth: &'a SelfManaged, created_by: Caller, name: String }
struct CreateServiceUserNameIsValid<'a> { auth: &'a SelfManaged, created_by: Caller, name: String }
struct CreateServiceUserNameIsAvailable<'a> { auth: &'a SelfManaged, created_by: Caller, name: ServiceName }
struct CreateServiceUserRoleExists<'a> { auth: &'a SelfManaged, created_by: Caller, name: ServiceName }
struct CreateServiceUserReady<'a> { auth: &'a SelfManaged, created_by: Caller, name: ServiceName, role: Role }

impl<'a> CreateServiceUser<CreateServiceUserIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, name: String) -> Self {
        Self { state: CreateServiceUserIsAuthenticated { auth, name } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateServiceUser<CreateServiceUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: CreateServiceUserIsAuthenticated { auth, name } } = self;
        let created_by = auth.authenticate(bearer).await?;
        Ok(CreateServiceUser { state: CreateServiceUserHasPermission { auth, created_by, name } })
    }
}

impl<'a> CreateServiceUser<CreateServiceUserHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<CreateServiceUser<CreateServiceUserNameIsValid<'a>>, anyhow::Error> {
        let Self { state: CreateServiceUserHasPermission { auth, created_by, name } } = self;
        auth.check_permission_to(&created_by.id, Operation::CreateServiceUser, &[PermissionType::ServiceUserEdit].into()).await?;
        Ok(CreateServiceUser { state: CreateServiceUserNameIsValid { auth, created_by, name } })
    }
}

impl<'a> CreateServiceUser<CreateServiceUserNameIsValid<'a>> {
    pub fn check_name_is_valid(self) -> Result<CreateServiceUser<CreateServiceUserNameIsAvailable<'a>>, anyhow::Error> {
        let Self { state: CreateServiceUserNameIsValid { auth, created_by, name } } = self;
        let name = parse_service_name(name)?;
        Ok(CreateServiceUser { state: CreateServiceUserNameIsAvailable { auth, created_by, name } })
    }
}

impl<'a> CreateServiceUser<CreateServiceUserNameIsAvailable<'a>> {
    pub async fn check_name_is_available(self) -> Result<CreateServiceUser<CreateServiceUserRoleExists<'a>>, anyhow::Error> {
        let Self { state: CreateServiceUserNameIsAvailable { auth, created_by, name } } = self;
        let mut auth_db = auth.auth_db.clone();

        if ServiceUser::filter_by_name(name.clone()).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A service user with that name already exists").into());
        }

        Ok(CreateServiceUser { state: CreateServiceUserRoleExists { auth, created_by, name } })
    }
}

impl<'a> CreateServiceUser<CreateServiceUserRoleExists<'a>> {
    pub async fn check_role_exists(self, role_id: RoleId) -> Result<CreateServiceUser<CreateServiceUserReady<'a>>, anyhow::Error> {
        let Self { state: CreateServiceUserRoleExists { auth, created_by, name } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "That role no longer exists").into());
        };

        Ok(CreateServiceUser { state: CreateServiceUserReady { auth, created_by, name, role } })
    }
}

impl<'a> CreateServiceUser<CreateServiceUserReady<'a>> {
    pub async fn create_service_user(self) -> Result<ServiceUser, anyhow::Error> {
        let Self { state: CreateServiceUserReady { auth, created_by, name, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let service_user = toasty::create!(ServiceUser {
            id: UserId::new(&now),
            name,
            role_id: role.id,
            created_at: now,
        }).exec(&mut auth_db).await?;
        auth.events.publish(Event::new(None, Some(created_by.id), EventDetails::ServiceUserCreated(ServiceUserCreated {
            service_user: service_user.clone().into(),
            role: role.clone().into(),
        })));

        info!("{} created the {} service user with the {} role", created_by.name, service_user.name, role.name);

        Ok(service_user)
    }
}

struct SetServiceUserRole<S> { state: S }
struct SetServiceUserRoleIsAuthenticated<'a> { auth: &'a SelfManaged, service_user_id: UserId, role_id: RoleId }
struct SetServiceUserRoleHasPermission<'a> { auth: &'a SelfManaged, service_user_id: UserId, role_id: RoleId, edited_by: Caller }
struct SetServiceUserRoleIsNotSelf<'a> { auth: &'a SelfManaged, service_user_id: UserId, role_id: RoleId, edited_by: Caller }
struct SetServiceUserRoleServiceUserExists<'a> { auth: &'a SelfManaged, service_user_id: UserId, role_id: RoleId, edited_by: Caller }
struct SetServiceUserRoleRolesExist<'a> { auth: &'a SelfManaged, role_id: RoleId, edited_by: Caller, service_user: ServiceUser }
struct SetServiceUserRoleOutranks<'a> { auth: &'a SelfManaged, edited_by: Caller, service_user: ServiceUser, old_role: Role, new_role: Role }
struct SetServiceUserRoleReady<'a> { auth: &'a SelfManaged, edited_by: Caller, service_user: ServiceUser, old_role: Role, new_role: Role }

impl<'a> SetServiceUserRole<SetServiceUserRoleIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, service_user_id: UserId, role_id: RoleId) -> Self {
        Self { state: SetServiceUserRoleIsAuthenticated { auth, service_user_id, role_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<SetServiceUserRole<SetServiceUserRoleHasPermission<'a>>, anyhow::Error> {
        let Self { state: SetServiceUserRoleIsAuthenticated { auth, service_user_id, role_id } } = self;
        let edited_by = auth.authenticate(bearer).await?;
        Ok(SetServiceUserRole { state: SetServiceUserRoleHasPermission { auth, service_user_id, role_id, edited_by } })
    }
}

impl<'a> SetServiceUserRole<SetServiceUserRoleHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<SetServiceUserRole<SetServiceUserRoleIsNotSelf<'a>>, anyhow::Error> {
        let Self { state: SetServiceUserRoleHasPermission { auth, service_user_id, role_id, edited_by } } = self;
        auth.check_permission_to(&edited_by.id, Operation::SetServiceUserRole, &[PermissionType::ServiceUserEdit].into()).await?;
        Ok(SetServiceUserRole { state: SetServiceUserRoleIsNotSelf { auth, service_user_id, role_id, edited_by } })
    }
}

impl<'a> SetServiceUserRole<SetServiceUserRoleIsNotSelf<'a>> {
    pub fn check_is_not_self(self) -> Result<SetServiceUserRole<SetServiceUserRoleServiceUserExists<'a>>, anyhow::Error> {
        let Self { state: SetServiceUserRoleIsNotSelf { auth, service_user_id, role_id, edited_by } } = self;

        if edited_by.id == service_user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot change your own role").into());
        }

        Ok(SetServiceUserRole { state: SetServiceUserRoleServiceUserExists { auth, service_user_id, role_id, edited_by } })
    }
}

impl<'a> SetServiceUserRole<SetServiceUserRoleServiceUserExists<'a>> {
    pub async fn check_service_user_exists(self) -> Result<SetServiceUserRole<SetServiceUserRoleRolesExist<'a>>, anyhow::Error> {
        let Self { state: SetServiceUserRoleServiceUserExists { auth, service_user_id, role_id, edited_by } } = self;
        let service_user = auth.find_service_user(service_user_id).await?;
        Ok(SetServiceUserRole { state: SetServiceUserRoleRolesExist { auth, role_id, edited_by, service_user } })
    }
}

impl<'a> SetServiceUserRole<SetServiceUserRoleRolesExist<'a>> {
    pub async fn check_roles_exist(self) -> Result<SetServiceUserRole<SetServiceUserRoleOutranks<'a>>, anyhow::Error> {
        let Self { state: SetServiceUserRoleRolesExist { auth, role_id, edited_by, service_user } } = self;
        let mut auth_db = auth.auth_db.clone();

        let old_role = Role::filter_by_id(service_user.role_id).first().exec(&mut auth_db).await?;
        let new_role = Role::filter_by_id(role_id).first().exec(&mut auth_db).await?;
        let (Some(old_role), Some(new_role)) = (old_role, new_role) else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        Ok(SetServiceUserRole { state: SetServiceUserRoleOutranks { auth, edited_by, service_user, old_role, new_role } })
    }
}

impl<'a> SetServiceUserRole<SetServiceUserRoleOutranks<'a>> {
    // The service user's tokens get the new role's permissions, and whoever changes it may have one of them
    pub async fn check_outranks_roles(self) -> Result<SetServiceUserRole<SetServiceUserRoleReady<'a>>, anyhow::Error> {
        let Self { state: SetServiceUserRoleOutranks { auth, edited_by, service_user, old_role, new_role } } = self;

        auth.check_has_permissions_of_role(&edited_by.id, Operation::SetServiceUserRole, &old_role.id, "You cannot change the role of a service user with permissions you do not have").await?;
        auth.check_has_permissions_of_role(&edited_by.id, Operation::SetServiceUserRole, &new_role.id, "You cannot give a service user a role with permissions you do not have").await?;

        Ok(SetServiceUserRole { state: SetServiceUserRoleReady { auth, edited_by, service_user, old_role, new_role } })
    }
}

impl<'a> SetServiceUserRole<SetServiceUserRoleReady<'a>> {
    pub async fn set_service_user_role(self) -> Result<ServiceUser, anyhow::Error> {
        let Self { state: SetServiceUserRoleReady { auth, edited_by, mut service_user, old_role, new_role } } = self;
        let mut auth_db = auth.auth_db.clone();

        if old_role.id == new_role.id {
            return Ok(service_user);
        }

        toasty::update!(service_user { role_id: new_role.id }).exec(&mut auth_db).await?;
        auth.events.publish(Event::new(None, Some(edited_by.id), EventDetails::ServiceUserRoleChanged(ServiceUserRoleChanged {
            service_user: service_user.clone().into(),
            role: new_role.clone().into(),
            old_role: old_role.clone().into(),
        })));

        info!("{} moved the {} service user from the {} role to {}", edited_by.name, service_user.name, old_role.name, new_role.name);

        Ok(service_user)
    }
}

struct DeleteServiceUser<S> { state: S }
struct DeleteServiceUserIsAuthenticated<'a> { auth: &'a SelfManaged, service_user_id: UserId }
struct DeleteServiceUserHasPermission<'a> { auth: &'a SelfManaged, service_user_id: UserId, deleted_by: Caller }
struct DeleteServiceUserIsNotSelf<'a> { auth: &'a SelfManaged, service_user_id: UserId, deleted_by: Caller }
struct DeleteServiceUserReady<'a> { auth: &'a SelfManaged, service_user_id: UserId, deleted_by: Caller }

impl<'a> DeleteServiceUser<DeleteServiceUserIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, service_user_id: UserId) -> Self {
        Self { state: DeleteServiceUserIsAuthenticated { auth, service_user_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DeleteServiceUser<DeleteServiceUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: DeleteServiceUserIsAuthenticated { auth, service_user_id } } = self;
        let deleted_by = auth.authenticate(bearer).await?;
        Ok(DeleteServiceUser { state: DeleteServiceUserHasPermission { auth, service_user_id, deleted_by } })
    }
}

impl<'a> DeleteServiceUser<DeleteServiceUserHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<DeleteServiceUser<DeleteServiceUserIsNotSelf<'a>>, anyhow::Error> {
        let Self { state: DeleteServiceUserHasPermission { auth, service_user_id, deleted_by } } = self;
        auth.check_permission_to(&deleted_by.id, Operation::DeleteServiceUser, &[PermissionType::ServiceUserEdit].into()).await?;
        Ok(DeleteServiceUser { state: DeleteServiceUserIsNotSelf { auth, service_user_id, deleted_by } })
    }
}

impl<'a> DeleteServiceUser<DeleteServiceUserIsNotSelf<'a>> {
    pub fn check_is_not_self(self) -> Result<DeleteServiceUser<DeleteServiceUserReady<'a>>, anyhow::Error> {
        let Self { state: DeleteServiceUserIsNotSelf { auth, service_user_id, deleted_by } } = self;

        if deleted_by.id == service_user_id {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "You cannot remove your own account").into());
        }

        Ok(DeleteServiceUser { state: DeleteServiceUserReady { auth, service_user_id, deleted_by } })
    }
}

impl<'a> DeleteServiceUser<DeleteServiceUserReady<'a>> {
    pub async fn delete_service_user(self) -> Result<(), anyhow::Error> {
        let Self { state: DeleteServiceUserReady { auth, service_user_id, deleted_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let mut tx = auth_db.transaction().await?;
        let (service_user, event) = {
            let Some(service_user) = ServiceUser::filter_by_id(service_user_id).first().exec(&mut tx).await? else {
                return Err(HttpError::new(StatusCode::NOT_FOUND, "That service user no longer exists").into());
            };
            let Some(role) = Role::filter_by_id(service_user.role_id).first().exec(&mut tx).await? else {
                return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
            };

            ServiceToken::filter_by_service_user_id(service_user_id).delete().exec(&mut tx).await?;
            ServiceUser::filter_by_id(service_user_id).delete().exec(&mut tx).await?;

            let event = Event::new(None, Some(deleted_by.id), EventDetails::ServiceUserDeleted(ServiceUserDeleted {
                service_user: service_user.clone().into(),
                role: role.into(),
            }));
            (service_user, event)
        };
        tx.commit().await?;
        auth.events.publish(event);

        info!("{} deleted the {} service user and its tokens", deleted_by.name, service_user.name);

        Ok(())
    }
}

pub(super) fn parse_service_name(name: String) -> Result<ServiceName, anyhow::Error> {
    ServiceName::try_new(name).map_err(|err| HttpError::new(StatusCode::BAD_REQUEST, err.to_string()).into())
}

impl SelfManaged {
    pub(super) async fn find_service_user(&self, service_user_id: UserId) -> Result<ServiceUser, anyhow::Error> {
        let mut auth_db = self.auth_db.clone();
        match ServiceUser::filter_by_id(service_user_id).first().exec(&mut auth_db).await? {
            Some(service_user) => Ok(service_user),
            None => Err(HttpError::new(StatusCode::NOT_FOUND, "That service user no longer exists").into()),
        }
    }

    pub(crate) async fn get_all_service_users(&self, bearer: &Authorization<Bearer>) -> Result<Vec<ServiceUser>, anyhow::Error> {
        GetAllServiceUsers::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_all_service_users().await
    }

    pub(crate) async fn create_service_user(&self, bearer: &Authorization<Bearer>, name: String, role_id: RoleId) -> Result<ServiceUser, anyhow::Error> {
        CreateServiceUser::new(self, name)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_name_is_valid()?
            .check_name_is_available().await?
            .check_role_exists(role_id).await?
            .create_service_user().await
    }

    pub(crate) async fn set_service_user_role(&self, bearer: &Authorization<Bearer>, service_user_id: UserId, role_id: RoleId) -> Result<ServiceUser, anyhow::Error> {
        SetServiceUserRole::new(self, service_user_id, role_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_is_not_self()?
            .check_service_user_exists().await?
            .check_roles_exist().await?
            .check_outranks_roles().await?
            .set_service_user_role().await
    }

    pub(crate) async fn delete_service_user(&self, bearer: &Authorization<Bearer>, service_user_id: UserId) -> Result<(), anyhow::Error> {
        DeleteServiceUser::new(self, service_user_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_is_not_self()?
            .delete_service_user().await
    }
}
