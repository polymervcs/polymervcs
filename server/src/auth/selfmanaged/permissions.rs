use std::collections::{HashMap, HashSet};

use common::{auth::{permission::{Permission, PermissionType}, role::{Role, RoleId}, rolepermission::RolePermission, user::User, userrole::UserRole}, db::user::UserId};
use dioxus::prelude::*;
use itertools::Itertools;

use crate::auth::SelfManaged;

struct GetPermissions<S> { state: S }
struct GetPermissionsIsAuthenticated<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType> }
struct GetPermissionsHasPermission<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType>, user: User }
struct GetPermissionsReady<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType> }

impl<'a> GetPermissions<GetPermissionsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, permission_types: Vec<PermissionType>) -> Self {
        Self { state: GetPermissionsIsAuthenticated { auth, permission_types } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetPermissions<GetPermissionsHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsIsAuthenticated { auth, permission_types } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetPermissions { state: GetPermissionsHasPermission { auth, permission_types, user } })
    }
}

impl<'a> GetPermissions<GetPermissionsHasPermission<'a>> {
    pub async fn check(self) -> Result<GetPermissions<GetPermissionsReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsHasPermission { auth, permission_types, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::PermissionList].into()).await?;
        Ok(GetPermissions { state: GetPermissionsReady { auth, permission_types } })
    }
}

impl<'a> GetPermissions<GetPermissionsReady<'a>> {
    pub async fn get(self) -> Result<HashMap<PermissionType, Permission>, anyhow::Error> {
        let Self { state: GetPermissionsReady { auth, permission_types } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(Permission::filter(Permission::fields().permission_type().in_list(permission_types))
            .select((Permission::fields().permission_type(), Permission::fields()))
            .exec(&mut auth_db).await?
            .into_iter().collect()
        )
    }
}

struct GetAllPermissions<S> { state: S }
struct GetAllPermissionsIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetAllPermissionsHasPermission<'a> { auth: &'a SelfManaged, user: User }
struct GetAllPermissionsReady<'a> { auth: &'a SelfManaged }

impl<'a> GetAllPermissions<GetAllPermissionsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetAllPermissionsIsAuthenticated { auth } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetAllPermissions<GetAllPermissionsHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllPermissionsIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetAllPermissions { state: GetAllPermissionsHasPermission { auth, user } })
    }
}

impl<'a> GetAllPermissions<GetAllPermissionsHasPermission<'a>> {
    pub async fn check(self) -> Result<GetAllPermissions<GetAllPermissionsReady<'a>>, anyhow::Error> {
        let Self { state: GetAllPermissionsHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::PermissionList].into()).await?;
        Ok(GetAllPermissions { state: GetAllPermissionsReady { auth } })
    }
}

impl<'a> GetAllPermissions<GetAllPermissionsReady<'a>> {
    pub async fn get(self) -> Result<Vec<Permission>, anyhow::Error> {
        let Self { state: GetAllPermissionsReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(Permission::all().exec(&mut auth_db).await?)
    }
}

struct GetPermissionsForUser<S> { state: S }
struct GetPermissionsForUserIsAuthenticated<'a> { auth: &'a SelfManaged, user_id: UserId }
struct GetPermissionsForUserHasPermission<'a> { auth: &'a SelfManaged, user_id: UserId, checking_user: User }
struct GetPermissionsForUserReady<'a> { auth: &'a SelfManaged, user_id: UserId }

impl<'a> GetPermissionsForUser<GetPermissionsForUserIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, user_id: UserId) -> Self {
        Self { state: GetPermissionsForUserIsAuthenticated { auth, user_id } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetPermissionsForUser<GetPermissionsForUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForUserIsAuthenticated { auth, user_id } } = self;
        let (checking_user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetPermissionsForUser { state: GetPermissionsForUserHasPermission { auth, user_id, checking_user } })
    }
}

impl<'a> GetPermissionsForUser<GetPermissionsForUserHasPermission<'a>> {
    pub async fn check(self) -> Result<GetPermissionsForUser<GetPermissionsForUserReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForUserHasPermission { auth, user_id, checking_user } } = self;
        auth.check_permission_to(&checking_user.id, &[PermissionType::PermissionList].into()).await?;
        Ok(GetPermissionsForUser { state: GetPermissionsForUserReady { auth, user_id } })
    }
}

impl<'a> GetPermissionsForUser<GetPermissionsForUserReady<'a>> {
    pub async fn get(self) -> Result<HashSet<PermissionType>, anyhow::Error> {
        let Self { state: GetPermissionsForUserReady { auth, user_id } } = self;
        let mut auth_db = auth.auth_db.clone();
        Ok(User::filter_by_id(user_id).role().permissions()
            .select(Permission::fields().permission_type())
            .exec(&mut auth_db).await?
            .into_iter().collect())
    }
}

struct GetPermissionsForAllUsers<S> { state: S }
struct GetPermissionsForAllUsersIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetPermissionsForAllUsersHasPermission<'a> { auth: &'a SelfManaged, user: User }
struct GetPermissionsForAllUsersReady<'a> { auth: &'a SelfManaged }

impl<'a> GetPermissionsForAllUsers<GetPermissionsForAllUsersIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetPermissionsForAllUsersIsAuthenticated { auth } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetPermissionsForAllUsers<GetPermissionsForAllUsersHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllUsersIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetPermissionsForAllUsers { state: GetPermissionsForAllUsersHasPermission { auth, user } })
    }
}

impl<'a> GetPermissionsForAllUsers<GetPermissionsForAllUsersHasPermission<'a>> {
    pub async fn check(self) -> Result<GetPermissionsForAllUsers<GetPermissionsForAllUsersReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllUsersHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::UserList].into()).await?;
        Ok(GetPermissionsForAllUsers { state: GetPermissionsForAllUsersReady { auth } })
    }
}

impl<'a> GetPermissionsForAllUsers<GetPermissionsForAllUsersReady<'a>> {
    pub async fn get(self) -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllUsersReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        let user_roles = UserRole::all().exec(&mut auth_db).await?
            .into_iter().map(|user_role| (user_role.user_id.clone(), user_role))
            .collect::<HashMap<UserId, UserRole>>();

        let role_permission_types = RolePermission::all().exec(&mut auth_db).await?
            .into_iter().map(|role_permission| (role_permission.role_id.clone(), role_permission.permission_type.clone()))
            .into_group_map();

        Ok(user_roles.into_iter()
            .map(|(user_id, user_role)| (user_id, role_permission_types.get(&user_role.role_id).cloned().unwrap_or_default()))
            .collect())
    }
}

struct GetPermissionsForAllRoles<S> { state: S }
struct GetPermissionsForAllRolesIsAuthenticated<'a> { auth: &'a SelfManaged }
struct GetPermissionsForAllRolesHasPermission<'a> { auth: &'a SelfManaged, user: User }
struct GetPermissionsForAllRolesReady<'a> { auth: &'a SelfManaged }

impl<'a> GetPermissionsForAllRoles<GetPermissionsForAllRolesIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: GetPermissionsForAllRolesIsAuthenticated { auth } }
    }
    pub async fn check(self, access_token: &str) -> Result<GetPermissionsForAllRoles<GetPermissionsForAllRolesHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllRolesIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        Ok(GetPermissionsForAllRoles { state: GetPermissionsForAllRolesHasPermission { auth, user } })
    }
}

impl<'a> GetPermissionsForAllRoles<GetPermissionsForAllRolesHasPermission<'a>> {
    pub async fn check(self) -> Result<GetPermissionsForAllRoles<GetPermissionsForAllRolesReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllRolesHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::RoleList].into()).await?;
        Ok(GetPermissionsForAllRoles { state: GetPermissionsForAllRolesReady { auth } })
    }
}

impl<'a> GetPermissionsForAllRoles<GetPermissionsForAllRolesReady<'a>> {
    pub async fn get(self) -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllRolesReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();

        let mut permissions: HashMap<RoleId, HashSet<PermissionType>> = Role::all()
            .select(Role::fields().id())
            .exec(&mut auth_db).await?
            .into_iter().map(|role_id| (role_id, HashSet::new()))
            .collect();

        for (role_id, permission_type) in RolePermission::all()
            .select((RolePermission::fields().role_id(), RolePermission::fields().permission().permission_type()))
            .exec(&mut auth_db).await? {
            permissions.entry(role_id).or_default().insert(permission_type);
        }

        Ok(permissions)
    }
}

impl SelfManaged {
    pub(crate) async fn check_permission_to(&self, user_id: &UserId, permissions: &HashSet<PermissionType>) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();

        let user_permissions = User::filter_by_id(user_id).role().permissions()
            .filter(Permission::fields().permission_type().in_list(Vec::from_iter(permissions)))
            .exec(&mut auth_db).await?;
        let user_permission_types: HashSet<PermissionType> = user_permissions.into_iter()
            .map(|permssion| permssion.permission_type)
            .collect();

        match &user_permission_types == permissions {
            true => Ok(()),
            false => Err(HttpError::new(StatusCode::FORBIDDEN, "You do not have permission to do that").into())
        }
    }

    pub(crate) async fn get_permissions(&self, access_token: &str, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Permission>, anyhow::Error> {
        let is_authenticated = GetPermissions::<GetPermissionsIsAuthenticated>::new(self, permission_types);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }

    pub(crate) async fn get_all_permissions(&self, access_token: &str) -> Result<Vec<Permission>, anyhow::Error> {
        let is_authenticated = GetAllPermissions::<GetAllPermissionsIsAuthenticated>::new(self);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }

    pub(crate) async fn get_permissions_for_user(&self, access_token: &str, user_id: UserId) -> Result<HashSet<PermissionType>, anyhow::Error> {
        let is_authenticated = GetPermissionsForUser::<GetPermissionsForUserIsAuthenticated>::new(self, user_id);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }

    pub(crate) async fn get_permissions_for_all_users(&self, access_token: &str) -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error> {
        let is_authenticated = GetPermissionsForAllUsers::<GetPermissionsForAllUsersIsAuthenticated>::new(self);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }

    pub(crate) async fn get_permissions_for_all_roles(&self, access_token: &str) -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error> {
        let is_authenticated = GetPermissionsForAllRoles::<GetPermissionsForAllRolesIsAuthenticated>::new(self);
        let has_permission = is_authenticated.check(access_token).await?;
        let ready = has_permission.check().await?;
        ready.get().await
    }
}
