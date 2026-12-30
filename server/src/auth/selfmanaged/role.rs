use std::collections::{HashMap, HashSet};

use common::{auth::{caller::Caller, permission::{Permission, PermissionType}, role::{Role, RoleId}, rolepermission::RolePermission, serviceuser::ServiceUser, userrole::UserRole}, db::user::UserId};
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use enum_iterator::all;
use itertools::Itertools;
use jiff::Timestamp;

use crate::{
    auth::SelfManaged,
    events::{
        details::{rolecreated::RoleCreated, roledeleted::RoleDeleted, rolepermissionschanged::RolePermissionsChanged, rolerenamed::RoleRenamed},
        event::Event,
        eventdetails::EventDetails,
        operation::Operation,
    },
};

struct GetAllRoles<S> { state: S }
struct GetAllRolesIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllRolesHasPermission<'a> { auth: &'a SelfManaged, user: Caller }
struct GetAllRolesReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllRoles<GetAllRolesIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllRolesIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetAllRoles<GetAllRolesHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllRolesIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(GetAllRoles { state: GetAllRolesHasPermission { auth, user } })
    }
}

impl<'a> GetAllRoles<GetAllRolesHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetAllRoles<GetAllRolesReady<'a>>, anyhow::Error> {
        let Self { state: GetAllRolesHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetAllRoles, &[PermissionType::RoleList].into()).await?;
        Ok(GetAllRoles { state: GetAllRolesReady { auth } })
    }
}

impl<'a> GetAllRoles<GetAllRolesReady<'a>> {
    pub async fn get_all_roles(self) -> Result<HashMap<RoleId, Role>, anyhow::Error> {
        let Self { state: GetAllRolesReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(Role::all().exec(&mut auth_db).await?
            .into_iter().map(|r| (r.id, r.clone()))
            .collect())
    }
}

struct GetRolesForAllUsers<S> { state: S }
struct GetRolesForAllUsersIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetRolesForAllUsersHasPermission<'a> { auth: &'a SelfManaged, user: Caller }
struct GetRolesForAllUsersReady<'a> { auth: &'a SelfManaged }

impl<'a> GetRolesForAllUsers<GetRolesForAllUsersIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetRolesForAllUsersIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetRolesForAllUsers<GetRolesForAllUsersHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetRolesForAllUsersIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(GetRolesForAllUsers { state: GetRolesForAllUsersHasPermission { auth, user } })
    }
}

impl<'a> GetRolesForAllUsers<GetRolesForAllUsersHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetRolesForAllUsers<GetRolesForAllUsersReady<'a>>, anyhow::Error> {
        let Self { state: GetRolesForAllUsersHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetRolesForAllUsers, &[PermissionType::PermissionList, PermissionType::UserList].into()).await?;
        Ok(GetRolesForAllUsers { state: GetRolesForAllUsersReady { auth } })
    }
}

impl<'a> GetRolesForAllUsers<GetRolesForAllUsersReady<'a>> {
    pub async fn get_roles_for_all_users(self) -> Result<HashMap<UserId, Role>, anyhow::Error> {
        let Self { state: GetRolesForAllUsersReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(UserRole::all()
            .select((UserRole::fields().user_id(), UserRole::fields().role()))
            .exec(&mut auth_db).await?
            .into_iter().collect())
    }
}

struct GetRolesForPermissionTypes<S> { state: S }
struct GetRolesForPermissionTypesIsAuthenticated<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType> }
struct GetRolesForPermissionTypesHasPermission<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType>, user: Caller }
struct GetRolesForPermissionTypesReady<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType> }

impl<'a> GetRolesForPermissionTypes<GetRolesForPermissionTypesIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, permission_types: Vec<PermissionType>) -> Self {
        Self { state: GetRolesForPermissionTypesIsAuthenticated { auth, permission_types } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetRolesForPermissionTypes<GetRolesForPermissionTypesHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetRolesForPermissionTypesIsAuthenticated { auth, permission_types } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(GetRolesForPermissionTypes { state: GetRolesForPermissionTypesHasPermission { auth, permission_types, user } })
    }
}

impl<'a> GetRolesForPermissionTypes<GetRolesForPermissionTypesHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetRolesForPermissionTypes<GetRolesForPermissionTypesReady<'a>>, anyhow::Error> {
        let Self { state: GetRolesForPermissionTypesHasPermission { auth, permission_types, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetRolesForPermissionTypes, &[PermissionType::PermissionList, PermissionType::RoleList].into()).await?;
        Ok(GetRolesForPermissionTypes { state: GetRolesForPermissionTypesReady { auth, permission_types } })
    }
}

impl<'a> GetRolesForPermissionTypes<GetRolesForPermissionTypesReady<'a>> {
    pub async fn get_roles_for_permission_types(self) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error> {
        let Self { state: GetRolesForPermissionTypesReady { auth, permission_types } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(Permission::filter(Permission::fields().permission_type().in_list(permission_types)).roles()
            .select((Permission::fields().permission_type(), Role::fields()))
            .exec(&mut auth_db).await?
            .into_iter().into_group_map())
    }
}

struct SetRolePermissions<S> { state: S }
struct SetRolePermissionsIsAuthenticated<'a> { auth: &'a SelfManaged, role_id: RoleId, permission_types: HashSet<PermissionType> }
struct SetRolePermissionsHasPermission<'a> { auth: &'a SelfManaged, role_id: RoleId, permission_types: HashSet<PermissionType>, edited_by: Caller }
struct SetRolePermissionsRoleExists<'a> { auth: &'a SelfManaged, role_id: RoleId, permission_types: HashSet<PermissionType>, edited_by: Caller }
struct SetRolePermissionsRoleIsNotAdmin<'a> { auth: &'a SelfManaged, permission_types: HashSet<PermissionType>, edited_by: Caller, role: Role }
struct SetRolePermissionsReady<'a> { auth: &'a SelfManaged, permission_types: HashSet<PermissionType>, edited_by: Caller, role: Role }

impl<'a> SetRolePermissions<SetRolePermissionsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, role_id: RoleId, permission_types: HashSet<PermissionType>) -> Self {
        Self { state: SetRolePermissionsIsAuthenticated { auth, role_id, permission_types } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<SetRolePermissions<SetRolePermissionsHasPermission<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsIsAuthenticated { auth, role_id, permission_types } } = self;
        let edited_by = auth.authenticate(bearer).await?;
        Ok(SetRolePermissions { state: SetRolePermissionsHasPermission { auth, role_id, permission_types, edited_by } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<SetRolePermissions<SetRolePermissionsRoleExists<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsHasPermission { auth, role_id, permission_types, edited_by } } = self;
        auth.check_permission_to(&edited_by.id, Operation::SetRolePermissions, &[PermissionType::RoleEdit].into()).await?;
        Ok(SetRolePermissions { state: SetRolePermissionsRoleExists { auth, role_id, permission_types, edited_by } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsRoleExists<'a>> {
    pub async fn check_role_exists(self) -> Result<SetRolePermissions<SetRolePermissionsRoleIsNotAdmin<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsRoleExists { auth, role_id, permission_types, edited_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(&role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        Ok(SetRolePermissions { state: SetRolePermissionsRoleIsNotAdmin { auth, permission_types, edited_by, role } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsRoleIsNotAdmin<'a>> {
    pub fn check_role_is_not_admin(self) -> Result<SetRolePermissions<SetRolePermissionsReady<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsRoleIsNotAdmin { auth, permission_types, edited_by, role } } = self;

        if role.id == RoleId::ADMIN {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The admin role always has every permission").into());
        }

        Ok(SetRolePermissions { state: SetRolePermissionsReady { auth, permission_types, edited_by, role } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsReady<'a>> {
    pub async fn set_role_permissions(self) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error> {
        let Self { state: SetRolePermissionsReady { auth, permission_types, edited_by, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let new_permission_types: HashSet<PermissionType> = Permission::filter(Permission::fields().permission_type().in_list(Vec::from_iter(&permission_types)))
            .exec(&mut auth_db).await?
            .into_iter().map(|permission| permission.permission_type).collect();

        let mut tx = auth_db.transaction().await?;
        let event = {
            let old_permission_types: HashSet<PermissionType> = role.role_permissions().exec(&mut tx).await?
                .into_iter().map(|role_permission| role_permission.permission_type).collect();

            role.role_permissions().delete().exec(&mut tx).await?;
            for permission_type in &new_permission_types {
                toasty::create!(RolePermission {
                    role_id: role.id,
                    permission_type: permission_type.clone(),
                }).exec(&mut tx).await?;
            }

            Event::new(None, Some(edited_by.id), EventDetails::RolePermissionsChanged(RolePermissionsChanged {
                role: role.clone().into(),
                permission_types: in_order(&new_permission_types),
                old_permission_types: in_order(&old_permission_types),
            }))
        };
        tx.commit().await?;
        auth.events.publish(event);

        info!("{} changed what the {} role can do", edited_by.name, role.name);

        Ok((role.id, permission_types))
    }
}

struct CreateRole<S> { state: S }
struct CreateRoleIsAuthenticated<'a> { auth: &'a SelfManaged, new_role: &'a str }
struct CreateRoleHasPermission<'a> { auth: &'a SelfManaged, new_role: &'a str, created_by: Caller }
struct CreateRoleIsValid<'a> { auth: &'a SelfManaged, new_role: &'a str, created_by: Caller }
struct CreateRoleNameIsAvailable<'a> { auth: &'a SelfManaged, new_role: &'a str, created_by: Caller }
struct CreateRoleReady<'a> { auth: &'a SelfManaged, created_by: Caller, name: &'a str }

impl<'a> CreateRole<CreateRoleIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, new_role: &'a str) -> Self {
        Self { state: CreateRoleIsAuthenticated { auth, new_role } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateRole<CreateRoleHasPermission<'a>>, anyhow::Error> {
        let Self { state: CreateRoleIsAuthenticated { auth, new_role } } = self;
        let created_by = auth.authenticate(bearer).await?;
        Ok(CreateRole { state: CreateRoleHasPermission { auth, new_role, created_by } })
    }
}

impl<'a> CreateRole<CreateRoleHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<CreateRole<CreateRoleIsValid<'a>>, anyhow::Error> {
        let Self { state: CreateRoleHasPermission { auth, new_role, created_by } } = self;
        auth.check_permission_to(&created_by.id, Operation::CreateRole, &[PermissionType::RoleEdit].into()).await?;
        Ok(CreateRole { state: CreateRoleIsValid { auth, new_role, created_by } })
    }
}

impl<'a> CreateRole<CreateRoleIsValid<'a>> {
    pub fn check_name_is_valid(self) -> Result<CreateRole<CreateRoleNameIsAvailable<'a>>, anyhow::Error> {
        let Self { state: CreateRoleIsValid { auth, new_role, created_by } } = self;

        if new_role.is_empty() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "A valid role name is required").into());
        }

        Ok(CreateRole { state: CreateRoleNameIsAvailable { auth, new_role, created_by } })
    }
}

impl<'a> CreateRole<CreateRoleNameIsAvailable<'a>> {
    pub async fn check_name_is_available(self) -> Result<CreateRole<CreateRoleReady<'a>>, anyhow::Error> {
        let Self { state: CreateRoleNameIsAvailable { auth, new_role, created_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        if Role::filter_by_name(new_role).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A role with that name already exists").into());
        }

        Ok(CreateRole { state: CreateRoleReady { auth, created_by, name: new_role } })
    }
}

impl<'a> CreateRole<CreateRoleReady<'a>> {
    pub async fn create_role(self) -> Result<Role, anyhow::Error> {
        let Self { state: CreateRoleReady { auth, created_by, name } } = self;
        let mut auth_db = auth.auth_db.clone();

        let role = toasty::create!(Role {
            id: RoleId::new(&Timestamp::now()),
            name: name,
        }).exec(&mut auth_db).await?;
        auth.events.publish(Event::new(None, Some(created_by.id), EventDetails::RoleCreated(RoleCreated { role: role.clone().into() })));

        info!("{} created the {} role", created_by.name, role.name);

        Ok(role)
    }
}

struct RenameRole<S> { state: S }
struct RenameRoleIsAuthenticated<'a> { auth: &'a SelfManaged, role_id: RoleId, name: String }
struct RenameRoleHasPermission<'a> { auth: &'a SelfManaged, role_id: RoleId, name: String, renamed_by: Caller }
struct RenameRoleRoleExists<'a> { auth: &'a SelfManaged, role_id: RoleId, name: String, renamed_by: Caller }
struct RenameRoleRoleIsNotAdmin<'a> { auth: &'a SelfManaged, name: String, renamed_by: Caller, role: Role }
struct RenameRoleNameIsValid<'a> { auth: &'a SelfManaged, name: String, renamed_by: Caller, role: Role }
struct RenameRoleNameIsAvailable<'a> { auth: &'a SelfManaged, name: String, renamed_by: Caller, role: Role }
struct RenameRoleReady<'a> { auth: &'a SelfManaged, name: String, renamed_by: Caller, role: Role }

impl<'a> RenameRole<RenameRoleIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, role_id: RoleId, name: String) -> Self {
        Self { state: RenameRoleIsAuthenticated { auth, role_id, name } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<RenameRole<RenameRoleHasPermission<'a>>, anyhow::Error> {
        let Self { state: RenameRoleIsAuthenticated { auth, role_id, name } } = self;
        let renamed_by = auth.authenticate(bearer).await?;
        Ok(RenameRole { state: RenameRoleHasPermission { auth, role_id, name, renamed_by } })
    }
}

impl<'a> RenameRole<RenameRoleHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<RenameRole<RenameRoleRoleExists<'a>>, anyhow::Error> {
        let Self { state: RenameRoleHasPermission { auth, role_id, name, renamed_by } } = self;
        auth.check_permission_to(&renamed_by.id, Operation::RenameRole, &[PermissionType::RoleEdit].into()).await?;
        Ok(RenameRole { state: RenameRoleRoleExists { auth, role_id, name, renamed_by } })
    }
}

impl<'a> RenameRole<RenameRoleRoleExists<'a>> {
    pub async fn check_role_exists(self) -> Result<RenameRole<RenameRoleRoleIsNotAdmin<'a>>, anyhow::Error> {
        let Self { state: RenameRoleRoleExists { auth, role_id, name, renamed_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(&role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        Ok(RenameRole { state: RenameRoleRoleIsNotAdmin { auth, name, renamed_by, role } })
    }
}

impl<'a> RenameRole<RenameRoleRoleIsNotAdmin<'a>> {
    pub fn check_role_is_not_admin(self) -> Result<RenameRole<RenameRoleNameIsValid<'a>>, anyhow::Error> {
        let Self { state: RenameRoleRoleIsNotAdmin { auth, name, renamed_by, role } } = self;

        if role.id == RoleId::ADMIN {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The admin role cannot be renamed").into());
        }

        Ok(RenameRole { state: RenameRoleNameIsValid { auth, name, renamed_by, role } })
    }
}

impl<'a> RenameRole<RenameRoleNameIsValid<'a>> {
    pub fn check_name_is_valid(self) -> Result<RenameRole<RenameRoleNameIsAvailable<'a>>, anyhow::Error> {
        let Self { state: RenameRoleNameIsValid { auth, name, renamed_by, role } } = self;

        if name.trim().is_empty() {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "A role name is required").into());
        }

        Ok(RenameRole { state: RenameRoleNameIsAvailable { auth, name, renamed_by, role } })
    }
}

impl<'a> RenameRole<RenameRoleNameIsAvailable<'a>> {
    pub async fn check_name_is_available(self) -> Result<RenameRole<RenameRoleReady<'a>>, anyhow::Error> {
        let Self { state: RenameRoleNameIsAvailable { auth, name, renamed_by, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        if let Some(existing) = Role::filter_by_name(&name).first().exec(&mut auth_db).await? {
            if existing.id != role.id {
                return Err(HttpError::new(StatusCode::CONFLICT, "A role with that name already exists").into());
            }
        }

        Ok(RenameRole { state: RenameRoleReady { auth, name, renamed_by, role } })
    }
}

impl<'a> RenameRole<RenameRoleReady<'a>> {
    pub async fn rename_role(self) -> Result<Role, anyhow::Error> {
        let Self { state: RenameRoleReady { auth, name, renamed_by, mut role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let old_name = role.name.clone();
        toasty::update!(role { name: &name }).exec(&mut auth_db).await?;
        auth.events.publish(Event::new(None, Some(renamed_by.id), EventDetails::RoleRenamed(RoleRenamed {
            role: role.clone().into(),
            old_name: old_name.clone(),
        })));

        info!("{} renamed the {} role to {}", renamed_by.name, old_name, role.name);

        Ok(role)
    }
}

struct DeleteRole<S> { state: S }
struct DeleteRoleIsAuthenticated<'a> { auth: &'a SelfManaged, role_id: RoleId }
struct DeleteRoleHasPermission<'a> { auth: &'a SelfManaged, role_id: RoleId, deleted_by: Caller }
struct DeleteRoleRoleExists<'a> { auth: &'a SelfManaged, role_id: RoleId, deleted_by: Caller }
struct DeleteRoleRoleIsNotAdmin<'a> { auth: &'a SelfManaged, deleted_by: Caller, role: Role }
struct DeleteRoleRoleHasNoUsers<'a> { auth: &'a SelfManaged, deleted_by: Caller, role: Role }
struct DeleteRoleReady<'a> { auth: &'a SelfManaged, deleted_by: Caller, role: Role }

impl<'a> DeleteRole<DeleteRoleIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, role_id: RoleId) -> Self {
        Self { state: DeleteRoleIsAuthenticated { auth, role_id } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DeleteRole<DeleteRoleHasPermission<'a>>, anyhow::Error> {
        let Self { state: DeleteRoleIsAuthenticated { auth, role_id } } = self;
        let deleted_by = auth.authenticate(bearer).await?;
        Ok(DeleteRole { state: DeleteRoleHasPermission { auth, role_id, deleted_by } })
    }
}

impl<'a> DeleteRole<DeleteRoleHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<DeleteRole<DeleteRoleRoleExists<'a>>, anyhow::Error> {
        let Self { state: DeleteRoleHasPermission { auth, role_id, deleted_by } } = self;
        auth.check_permission_to(&deleted_by.id, Operation::DeleteRole, &[PermissionType::RoleEdit].into()).await?;
        Ok(DeleteRole { state: DeleteRoleRoleExists { auth, role_id, deleted_by } })
    }
}

impl<'a> DeleteRole<DeleteRoleRoleExists<'a>> {
    pub async fn check_role_exists(self) -> Result<DeleteRole<DeleteRoleRoleIsNotAdmin<'a>>, anyhow::Error> {
        let Self { state: DeleteRoleRoleExists { auth, role_id, deleted_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(&role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        Ok(DeleteRole { state: DeleteRoleRoleIsNotAdmin { auth, deleted_by, role } })
    }
}

impl<'a> DeleteRole<DeleteRoleRoleIsNotAdmin<'a>> {
    pub fn check_role_is_not_admin(self) -> Result<DeleteRole<DeleteRoleRoleHasNoUsers<'a>>, anyhow::Error> {
        let Self { state: DeleteRoleRoleIsNotAdmin { auth, deleted_by, role } } = self;

        if role.id == RoleId::ADMIN {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The admin role cannot be deleted").into());
        }

        Ok(DeleteRole { state: DeleteRoleRoleHasNoUsers { auth, deleted_by, role } })
    }
}

impl<'a> DeleteRole<DeleteRoleRoleHasNoUsers<'a>> {
    pub async fn check_role_has_no_users(self) -> Result<DeleteRole<DeleteRoleReady<'a>>, anyhow::Error> {
        let Self { state: DeleteRoleRoleHasNoUsers { auth, deleted_by, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        if UserRole::filter_by_role_id(&role.id).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Move any users out of that role before deleting it").into());
        }
        if ServiceUser::filter_by_role_id(role.id).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "Move any service users out of that role before deleting it").into());
        }

        Ok(DeleteRole { state: DeleteRoleReady { auth, deleted_by, role } })
    }
}

impl<'a> DeleteRole<DeleteRoleReady<'a>> {
    pub async fn delete_role(self) -> Result<(), anyhow::Error> {
        let Self { state: DeleteRoleReady { auth, deleted_by, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let mut tx = auth_db.transaction().await?;
        {
            role.role_permissions().delete().exec(&mut tx).await?;
            Role::filter_by_id(&role.id).delete().exec(&mut tx).await?;
        }
        let event = Event::new(None, Some(deleted_by.id), EventDetails::RoleDeleted(RoleDeleted { role: role.clone().into() }));
        tx.commit().await?;
        auth.events.publish(event);

        info!("{} deleted the {} role", deleted_by.name, role.name);

        Ok(())
    }
}

/// In the order permissions are listed in.
pub(super) fn in_order(permission_types: &HashSet<PermissionType>) -> Vec<PermissionType> {
    all::<PermissionType>().filter(|permission_type| permission_types.contains(permission_type)).collect()
}

impl SelfManaged {
    pub(crate) async fn get_all_roles(&self, bearer: &Authorization<Bearer>) -> Result<HashMap<RoleId, Role>, anyhow::Error> {
        GetAllRoles::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_all_roles().await
    }

    pub(crate) async fn get_roles_for_all_users(&self, bearer: &Authorization<Bearer>) -> Result<HashMap<UserId, Role>, anyhow::Error> {
        GetRolesForAllUsers::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_roles_for_all_users().await
    }

    pub(crate) async fn get_roles_for_permission_types(&self, bearer: &Authorization<Bearer>, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error> {
        GetRolesForPermissionTypes::new(self, permission_types)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_roles_for_permission_types().await
    }

    pub(crate) async fn set_role_permissions(&self, bearer: &Authorization<Bearer>, role_id: RoleId, permission_types: HashSet<PermissionType>) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error> {
        SetRolePermissions::new(self, role_id, permission_types)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_role_exists().await?
            .check_role_is_not_admin()?
            .set_role_permissions().await
    }
    
    pub(crate) async fn create_role(&self, bearer: &Authorization<Bearer>, new_role: &str) -> Result<Role, anyhow::Error> {
        CreateRole::new(self, new_role)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_name_is_valid()?
            .check_name_is_available().await?
            .create_role().await
    }

    pub(crate) async fn rename_role(&self, bearer: &Authorization<Bearer>, role_id: RoleId, name: String) -> Result<Role, anyhow::Error> {
        RenameRole::new(self, role_id, name)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_role_exists().await?
            .check_role_is_not_admin()?
            .check_name_is_valid()?
            .check_name_is_available().await?
            .rename_role().await
    }

    pub(crate) async fn delete_role(&self, bearer: &Authorization<Bearer>, role_id: RoleId) -> Result<(), anyhow::Error> {
        DeleteRole::new(self, role_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .check_role_exists().await?
            .check_role_is_not_admin()?
            .check_role_has_no_users().await?
            .delete_role().await
    }
}
