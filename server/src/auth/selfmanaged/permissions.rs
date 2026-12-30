use std::collections::{HashMap, HashSet};

use common::{auth::{permission::{Permission, PermissionType}, role::{Role, RoleId}, rolepermission::RolePermission, user::User, userrole::UserRole}, db::user::UserId};
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use itertools::Itertools;

use crate::{auth::{SelfManaged, selfmanaged::role::in_order}, events::{accessdenial::AccessDenial, operation::Operation}};

const FORBIDDEN_MESSAGE: &str = "You do not have permission to do that";

struct GetPermissions<S> { state: S }
struct GetPermissionsIsAuthenticated<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType> }
struct GetPermissionsHasPermission<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType>, user: User }
struct GetPermissionsReady<'a> { auth: &'a SelfManaged, permission_types: Vec<PermissionType> }

impl<'a> GetPermissions<GetPermissionsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, permission_types: Vec<PermissionType>) -> Self {
        Self { state: GetPermissionsIsAuthenticated { auth, permission_types } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetPermissions<GetPermissionsHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsIsAuthenticated { auth, permission_types } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(GetPermissions { state: GetPermissionsHasPermission { auth, permission_types, user } })
    }
}

impl<'a> GetPermissions<GetPermissionsHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetPermissions<GetPermissionsReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsHasPermission { auth, permission_types, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetPermissions, &[PermissionType::PermissionList].into()).await?;
        Ok(GetPermissions { state: GetPermissionsReady { auth, permission_types } })
    }
}

impl<'a> GetPermissions<GetPermissionsReady<'a>> {
    pub async fn get_permissions(self) -> Result<HashMap<PermissionType, Permission>, anyhow::Error> {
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
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetAllPermissions<GetAllPermissionsHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetAllPermissionsIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(GetAllPermissions { state: GetAllPermissionsHasPermission { auth, user } })
    }
}

impl<'a> GetAllPermissions<GetAllPermissionsHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetAllPermissions<GetAllPermissionsReady<'a>>, anyhow::Error> {
        let Self { state: GetAllPermissionsHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetAllPermissions, &[PermissionType::PermissionList].into()).await?;
        Ok(GetAllPermissions { state: GetAllPermissionsReady { auth } })
    }
}

impl<'a> GetAllPermissions<GetAllPermissionsReady<'a>> {
    pub async fn get_all_permissions(self) -> Result<Vec<Permission>, anyhow::Error> {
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
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetPermissionsForUser<GetPermissionsForUserHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForUserIsAuthenticated { auth, user_id } } = self;
        let (checking_user, _) = auth.authenticate(bearer).await?;
        Ok(GetPermissionsForUser { state: GetPermissionsForUserHasPermission { auth, user_id, checking_user } })
    }
}

impl<'a> GetPermissionsForUser<GetPermissionsForUserHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetPermissionsForUser<GetPermissionsForUserReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForUserHasPermission { auth, user_id, checking_user } } = self;
        auth.check_permission_to(&checking_user.id, Operation::GetPermissionsForUser, &[PermissionType::PermissionList].into()).await?;
        Ok(GetPermissionsForUser { state: GetPermissionsForUserReady { auth, user_id } })
    }
}

impl<'a> GetPermissionsForUser<GetPermissionsForUserReady<'a>> {
    pub async fn get_permissions_for_user(self) -> Result<HashSet<PermissionType>, anyhow::Error> {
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
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetPermissionsForAllUsers<GetPermissionsForAllUsersHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllUsersIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(GetPermissionsForAllUsers { state: GetPermissionsForAllUsersHasPermission { auth, user } })
    }
}

impl<'a> GetPermissionsForAllUsers<GetPermissionsForAllUsersHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetPermissionsForAllUsers<GetPermissionsForAllUsersReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllUsersHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetPermissionsForAllUsers, &[PermissionType::PermissionList, PermissionType::UserList].into()).await?;
        Ok(GetPermissionsForAllUsers { state: GetPermissionsForAllUsersReady { auth } })
    }
}

impl<'a> GetPermissionsForAllUsers<GetPermissionsForAllUsersReady<'a>> {
    pub async fn get_permissions_for_all_users(self) -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllUsersReady { auth } } = self;
        let mut auth_db = auth.auth_db.clone();
        let user_roles = UserRole::all().exec(&mut auth_db).await?
            .into_iter().map(|user_role| (user_role.user_id.clone(), user_role))
            .collect::<HashMap<UserId, UserRole>>();

        let role_permission_types = RolePermission::all().exec(&mut auth_db).await?
            .into_iter().map(|role_permission| (role_permission.role_id, role_permission.permission_type.clone()))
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
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<GetPermissionsForAllRoles<GetPermissionsForAllRolesHasPermission<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllRolesIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(GetPermissionsForAllRoles { state: GetPermissionsForAllRolesHasPermission { auth, user } })
    }
}

impl<'a> GetPermissionsForAllRoles<GetPermissionsForAllRolesHasPermission<'a>> {
    pub async fn check_has_permission_to(self) -> Result<GetPermissionsForAllRoles<GetPermissionsForAllRolesReady<'a>>, anyhow::Error> {
        let Self { state: GetPermissionsForAllRolesHasPermission { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::GetPermissionsForAllRoles, &[PermissionType::PermissionList, PermissionType::RoleList].into()).await?;
        Ok(GetPermissionsForAllRoles { state: GetPermissionsForAllRolesReady { auth } })
    }
}

impl<'a> GetPermissionsForAllRoles<GetPermissionsForAllRolesReady<'a>> {
    pub async fn get_permissions_for_all_roles(self) -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error> {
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
    /// Refuses `operation` unless the user has all of `permissions`, and publishes the refusal.
    pub(crate) async fn check_permission_to(&self, user_id: &UserId, operation: Operation, permissions: &HashSet<PermissionType>) -> Result<(), anyhow::Error> {
        self.check_permission_with_message(user_id, operation, permissions, FORBIDDEN_MESSAGE).await
    }

    /// As [`check_permission_to`](Self::check_permission_to), for every permission of the role `role_id`, refusing with `message`.
    pub(crate) async fn check_has_permissions_of_role(&self, user: &User, operation: Operation, role_id: &RoleId, message: &str) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();

        let role_permission_types: HashSet<PermissionType> = Role::filter_by_id(role_id).permissions()
            .select(Permission::fields().permission_type())
            .exec(&mut auth_db).await?
            .into_iter().collect();

        self.check_permission_with_message(&user.id, operation, &role_permission_types, message).await
    }

    /// As [`check_permission_to`](Self::check_permission_to), refusing with `message`.
    pub(crate) async fn check_permission_with_message(&self, user_id: &UserId, operation: Operation, permissions: &HashSet<PermissionType>, message: &str) -> Result<(), anyhow::Error> {
        match self.has_permissions(user_id, permissions).await? {
            true => Ok(()),
            false => Err(self.refuse(user_id, operation, permissions, message)),
        }
    }

    /// Refuses `operation` unless the user has the permission `any`, or it's their own and they have `own`, and publishes the
    /// refusal.
    pub(crate) async fn check_permission_to_any_or_own(&self, user_id: &UserId, operation: Operation, created_by: Option<&UserId>, any: PermissionType, own: PermissionType) -> Result<(), anyhow::Error> {
        let mut auth_db = self.auth_db.clone();

        let user_permission_types: HashSet<PermissionType> = User::filter_by_id(user_id).role().permissions()
            .filter(Permission::fields().permission_type().in_list(vec![any.clone(), own.clone()]))
            .select(Permission::fields().permission_type())
            .exec(&mut auth_db).await?
            .into_iter().collect();

        let is_own = created_by == Some(user_id);
        match user_permission_types.contains(&any) || (is_own && user_permission_types.contains(&own)) {
            true => Ok(()),
            // Either would do for their own, so it's the lesser one they needed
            false => Err(self.refuse(user_id, operation, &[if is_own { own } else { any }].into(), FORBIDDEN_MESSAGE)),
        }
    }

    async fn has_permissions(&self, user_id: &UserId, permissions: &HashSet<PermissionType>) -> Result<bool, anyhow::Error> {
        if permissions.is_empty() {
            return Ok(true);
        }
        let mut auth_db = self.auth_db.clone();

        let user_permission_types: HashSet<PermissionType> = User::filter_by_id(user_id).role().permissions()
            .filter(Permission::fields().permission_type().in_list(Vec::from_iter(permissions)))
            .select(Permission::fields().permission_type())
            .exec(&mut auth_db).await?
            .into_iter().collect();

        Ok(&user_permission_types == permissions)
    }

    fn refuse(&self, user_id: &UserId, operation: Operation, permissions: &HashSet<PermissionType>, message: &str) -> anyhow::Error {
        self.access_denials.publish(AccessDenial { user_id: *user_id, operation, permission_types: in_order(permissions) });
        HttpError::new(StatusCode::FORBIDDEN, message).into()
    }

    pub(crate) async fn get_permissions(&self, bearer: &Authorization<Bearer>, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Permission>, anyhow::Error> {
        GetPermissions::new(self, permission_types)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_permissions().await
    }

    pub(crate) async fn get_all_permissions(&self, bearer: &Authorization<Bearer>) -> Result<Vec<Permission>, anyhow::Error> {
        GetAllPermissions::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_all_permissions().await
    }

    pub(crate) async fn get_permissions_for_user(&self, bearer: &Authorization<Bearer>, user_id: UserId) -> Result<HashSet<PermissionType>, anyhow::Error> {
        GetPermissionsForUser::new(self, user_id)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_permissions_for_user().await
    }

    pub(crate) async fn get_permissions_for_all_users(&self, bearer: &Authorization<Bearer>) -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error> {
        GetPermissionsForAllUsers::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_permissions_for_all_users().await
    }

    pub(crate) async fn get_permissions_for_all_roles(&self, bearer: &Authorization<Bearer>) -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error> {
        GetPermissionsForAllRoles::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await?
            .get_permissions_for_all_roles().await
    }
}
