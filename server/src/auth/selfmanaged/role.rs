use std::collections::{HashMap, HashSet};

use common::{auth::{permission::{Permission, PermissionType}, role::{ROLE_ADMIN_ID, Role, RoleId}, rolepermission::RolePermission, user::User, userrole::UserRole}, db::user::UserId};
use dioxus::prelude::*;
use itertools::Itertools;

use crate::auth::SelfManaged;

struct GetAllRoles<S> { state: S }
struct GetAllRolesIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllRolesHasPermission<'a> { auth: &'a SelfManaged, user: User }
struct GetAllRolesReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllRoles<GetAllRolesIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllRolesIsAuthenticated { auth } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetAllRoles<GetAllRolesHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllRolesIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetAllRoles { state: GetAllRolesHasPermission { auth, user } })
    }
}

impl<'a> GetAllRoles<GetAllRolesHasPermission<'a>> {
    pub async fn check(self) -> Result<GetAllRoles<GetAllRolesReady<'a>>, anyhow::Error> {
        let Self { state: GetAllRolesHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::RoleList].into()).await?;
        Ok(GetAllRoles { state: GetAllRolesReady { auth } })
    }
}

impl<'a> GetAllRoles<GetAllRolesReady<'a>> {
    pub async fn get(self) -> Result<HashMap<RoleId, Role>, anyhow::Error> {
        let Self { state: GetAllRolesReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(Role::all().exec(&mut auth_db).await?
            .into_iter().map(|r| (r.id.clone(), r.clone()))
            .collect())
    }
}

struct GetRolesForAllUsers<S> { state: S }
struct GetRolesForAllUsersIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetRolesForAllUsersHasPermission<'a> { auth: &'a SelfManaged, user: User }
struct GetRolesForAllUsersReady<'a> { auth: &'a SelfManaged }

impl<'a> GetRolesForAllUsers<GetRolesForAllUsersIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetRolesForAllUsersIsAuthenticated { auth } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetRolesForAllUsers<GetRolesForAllUsersHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetRolesForAllUsersIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetRolesForAllUsers { state: GetRolesForAllUsersHasPermission { auth, user } })
    }
}

impl<'a> GetRolesForAllUsers<GetRolesForAllUsersHasPermission<'a>> {
    pub async fn check(self) -> Result<GetRolesForAllUsers<GetRolesForAllUsersReady<'a>>, anyhow::Error> {
        let Self { state: GetRolesForAllUsersHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::UserList].into()).await?;
        Ok(GetRolesForAllUsers { state: GetRolesForAllUsersReady { auth } })
    }
}

impl<'a> GetRolesForAllUsers<GetRolesForAllUsersReady<'a>> {
    pub async fn get(self) -> Result<HashMap<UserId, Role>, anyhow::Error> {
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
struct GetRolesForPermissionTypesHasPermission<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType>, user: User }
struct GetRolesForPermissionTypesReady<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType> }

impl<'a> GetRolesForPermissionTypes<GetRolesForPermissionTypesIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, permission_types: Vec<PermissionType>) -> Self {
        Self { state: GetRolesForPermissionTypesIsAuthenticated { auth, permission_types } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetRolesForPermissionTypes<GetRolesForPermissionTypesHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetRolesForPermissionTypesIsAuthenticated { auth, permission_types } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetRolesForPermissionTypes { state: GetRolesForPermissionTypesHasPermission { auth, permission_types, user } })
    }
}

impl<'a> GetRolesForPermissionTypes<GetRolesForPermissionTypesHasPermission<'a>> {
    pub async fn check(self) -> Result<GetRolesForPermissionTypes<GetRolesForPermissionTypesReady<'a>>, anyhow::Error> {
        let Self { state: GetRolesForPermissionTypesHasPermission { auth, permission_types, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::RoleList].into()).await?;
        Ok(GetRolesForPermissionTypes { state: GetRolesForPermissionTypesReady { auth, permission_types } })
    }
}

impl<'a> GetRolesForPermissionTypes<GetRolesForPermissionTypesReady<'a>> {
    pub async fn get(self) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error> {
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
struct SetRolePermissionsHasPermission<'a> { auth: &'a SelfManaged, role_id: RoleId, permission_types: HashSet<PermissionType>, edited_by: User }
struct SetRolePermissionsRoleExists<'a> { auth: &'a SelfManaged, role_id: RoleId, permission_types: HashSet<PermissionType>, edited_by: User }
struct SetRolePermissionsRoleIsNotAdmin<'a> { auth: &'a SelfManaged, permission_types: HashSet<PermissionType>, edited_by: User, role: Role }
struct SetRolePermissionsReady<'a> { auth: &'a SelfManaged, permission_types: HashSet<PermissionType>, edited_by: User, role: Role }

impl<'a> SetRolePermissions<SetRolePermissionsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, role_id: RoleId, permission_types: HashSet<PermissionType>) -> Self {
        Self { state: SetRolePermissionsIsAuthenticated { auth, role_id, permission_types } }
    }
    pub async fn check(self, access_token: &str) -> Result<SetRolePermissions<SetRolePermissionsHasPermission<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsIsAuthenticated { auth, role_id, permission_types } } = self;
        let (edited_by, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(SetRolePermissions { state: SetRolePermissionsHasPermission { auth, role_id, permission_types, edited_by } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsHasPermission<'a>> {
    pub async fn check(self) -> Result<SetRolePermissions<SetRolePermissionsRoleExists<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsHasPermission { auth, role_id, permission_types, edited_by } } = self;
        auth.check_permission_to(&edited_by.id, &[PermissionType::RoleEdit].into()).await?;
        Ok(SetRolePermissions { state: SetRolePermissionsRoleExists { auth, role_id, permission_types, edited_by } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsRoleExists<'a>> {
    pub async fn check(self) -> Result<SetRolePermissions<SetRolePermissionsRoleIsNotAdmin<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsRoleExists { auth, role_id, permission_types, edited_by } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(&role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        Ok(SetRolePermissions { state: SetRolePermissionsRoleIsNotAdmin { auth, permission_types, edited_by, role } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsRoleIsNotAdmin<'a>> {
    pub fn check(self) -> Result<SetRolePermissions<SetRolePermissionsReady<'a>>, anyhow::Error> {
        let Self { state: SetRolePermissionsRoleIsNotAdmin { auth, permission_types, edited_by, role } } = self;

        if role.id == ROLE_ADMIN_ID {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The admin role always has every permission").into());
        }

        Ok(SetRolePermissions { state: SetRolePermissionsReady { auth, permission_types, edited_by, role } })
    }
}

impl<'a> SetRolePermissions<SetRolePermissionsReady<'a>> {
    pub async fn set(self) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error> {
        let Self { state: SetRolePermissionsReady { auth, permission_types, edited_by, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let permissions = Permission::filter(Permission::fields().permission_type().in_list(Vec::from_iter(&permission_types)))
            .exec(&mut auth_db).await?;

        let mut tx = auth_db.transaction().await?;
        {
            role.role_permissions().delete().exec(&mut tx).await?;
            for permission in permissions {
                toasty::create!(RolePermission {
                    role_id: role.id.clone(),
                    permission_type: permission.permission_type,
                }).exec(&mut tx).await?;
            }
        }
        tx.commit().await?;

        info!("{} changed what the {} role can do", edited_by.email, role.name);

        Ok((role.id, permission_types))
    }
}

impl SelfManaged {
    pub(crate) async fn get_all_roles(&self, access_token: &str) -> Result<HashMap<RoleId, Role>, anyhow::Error> {
        info!("is_authenticated");
        let is_authenticated = GetAllRoles::<GetAllRolesIsAuthenticated>::new(self);
        info!("has_permission");
        let has_permission = is_authenticated.check(access_token).await?;
        info!("ready");
        let ready = has_permission.check().await?;
        info!("ready.get()");
        ready.get().await
    }

    pub(crate) async fn get_roles_for_all_users(&self, access_token: &str) -> Result<HashMap<UserId, Role>, anyhow::Error> {
        let is_authenticated = GetRolesForAllUsers::<GetRolesForAllUsersIsAuthenticated>::new(self);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }

    pub(crate) async fn get_roles_for_permission_types(&self, access_token: &str, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error> {
        let is_authenticated = GetRolesForPermissionTypes::<GetRolesForPermissionTypesIsAuthenticated>::new(self, permission_types);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }

    pub(crate) async fn set_role_permissions(&self, access_token: &str, role_id: RoleId, permission_types: HashSet<PermissionType>) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error> {
        let is_authenticated = SetRolePermissions::<SetRolePermissionsIsAuthenticated>::new(self, role_id, permission_types);
        let has_permission = is_authenticated.check(access_token).await?;
        let role_exists = has_permission.check().await?;
        let role_is_not_admin = role_exists.check().await?;
        let ready = role_is_not_admin.check()?;
        ready.set().await
    }
}
