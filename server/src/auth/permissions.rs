use std::collections::{HashMap, HashSet};

use common::{auth::{permission::{Permission, PermissionType}, role::{Role, RoleId}, user::User}, db::user::UserId};
use dioxus::prelude::*;
use itertools::Itertools;

use crate::auth::{Auth};

impl Auth {
    pub(crate) async fn check_permission_to(&self, user_id: &UserId, permissions: &HashSet<PermissionType>) -> Result<(), anyhow::Error> {        
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let auth_db = &mut self.auth_db()?;
        
        let user_permissions = User::filter_by_id(user_id).role().permissions()
            .filter(Permission::fields().permission_type().in_list(Vec::from_iter(permissions)))
            .exec(auth_db).await?;
        let user_permission_types: HashSet<PermissionType> = user_permissions.into_iter()
            .map(|permssion| permssion.permission_type)
            .collect();

        match &user_permission_types == permissions {
            true => Ok(()),
            false => Err(HttpError::new(StatusCode::FORBIDDEN, "You do not have permission to do that").into())
        }
    }

    pub(crate) async fn get_permissions(&self, access_token: &str, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Permission>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };
        let auth_db = &mut self.auth_db()?;

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::PermissionList].into()).await?;

        Ok(Permission::filter(Permission::fields().permission_type().in_list(permission_types))
            .select((Permission::fields().permission_type(), Permission::fields()))
            .exec(auth_db).await?
            .into_iter().collect()
        )
    }

    pub(crate) async fn get_all_permissions(&self, access_token: &str) -> Result<Vec<Permission>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else { return Ok(vec![]); };
        let auth_db = &mut self.auth_db()?;

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::PermissionList].into()).await?;

        Ok(Permission::all().exec(auth_db).await?)
    }

    pub(crate) async fn get_permissions_for_user(&self, access_token: &str, user_id: UserId) -> Result<HashSet<PermissionType>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let auth_db = &mut self.auth_db()?;

        let (checking_user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&checking_user.id, &[PermissionType::PermissionList].into()).await?;

        Ok(User::filter_by_id(user_id).role().permissions()
            .select(Permission::fields().permission_type())
            .exec(auth_db).await?
            .into_iter().collect())
    }

    pub(crate) async fn get_permissions_for_all_users(&self, access_token: &str) -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let auth_db = &mut self.auth_db()?;

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::UserList].into()).await?;

        Ok(User::all().role().permissions()
            .select((User::fields().id(), Permission::fields().permission_type()))
            .exec(auth_db).await?
            .into_iter().into_group_map())
    }

    pub(crate) async fn get_permissions_for_all_roles(&self, access_token: &str) -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let auth_db = &mut self.auth_db()?;

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::RoleList].into()).await?;

        Ok(Role::all().permissions()
            .select((Role::fields().id(), Permission::fields().permission_type()))
            .exec(auth_db).await?
            .into_iter().into_group_map()
            .into_iter().map(|(k, v)| (k, HashSet::from_iter(v)) )
            .collect()        
        )
    }
}