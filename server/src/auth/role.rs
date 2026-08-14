use std::collections::{HashMap, HashSet};

use common::{auth::{permission::{Permission, PermissionType}, role::{ROLE_ADMIN_ID, Role, RoleId}, rolepermission::RolePermission, user::User}, db::user::UserId};
use dioxus::prelude::*;
use itertools::Itertools;

use crate::auth::{Auth};

impl Auth {
    pub(crate) async fn get_all_roles(&self, access_token: &str) -> Result<HashMap<RoleId, Role>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let auth_db = &mut self.auth_db()?;

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::RoleList].into()).await?;

        Ok(Role::all()
            .select((Role::fields().id(), Role::fields()))
            .exec(auth_db).await?
            .into_iter().collect())
    }

    pub(crate) async fn get_roles_for_all_users(&self, access_token: &str) -> Result<HashMap<UserId, Role>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let auth_db = &mut self.auth_db()?;

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::UserList].into()).await?;

        Ok(User::all().role()
            .select((User::fields().id(), Role::fields()))
            .exec(auth_db).await?
            .into_iter().collect())
    }

    pub(crate) async fn get_roles_for_permission_types(&self, access_token: &str, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let auth_db = &mut self.auth_db()?;

        let (user, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&user.id, &[PermissionType::PermissionList, PermissionType::RoleList].into()).await?;

        Ok(Permission::filter(Permission::fields().permission_type().in_list(permission_types)).roles()
            .select((Permission::fields().permission_type(), Role::fields()))
            .exec(auth_db).await?
            .into_iter().into_group_map())
    }

    pub(crate) async fn set_role_permissions(&self, access_token: &str, role_id: RoleId, permission_types: HashSet<PermissionType>) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error> {
        let Auth::SelfManaged { .. } = &self else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "Server does not manage its own users").into());
        };

        let (edited_by, _) = self.authenticate(access_token).await?.or_unauthorized("Not signed in")?;
        self.check_permission_to(&edited_by.id, &[PermissionType::RoleEdit].into()).await?;
        
        let mut auth_db = self.auth_db()?;

        let Some(role) = Role::filter_by_id(&role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::NOT_FOUND, "That role no longer exists").into());
        };

        if role.id == ROLE_ADMIN_ID {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "The admin role always has every permission").into());
        }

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

        Ok((role_id, permission_types))
    }
}