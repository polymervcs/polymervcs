//pub(crate) mod polymervcs;
pub(crate) mod selfmanaged;

use std::{collections::{HashMap, HashSet}, path::PathBuf, sync::Arc};

use common::{auth::{ IAuth, loginsession::LoginSession, permission::{Permission, PermissionType}, role::{Role, RoleId}, session::Session, user::User, }, db::user::UserId,};
use dioxus::prelude::*;
use jsonwebtoken::{DecodingKey, EncodingKey};
use spire_enum::prelude::*;
use url::Url;

use crate::{mailer::Mailer, serverstate::ServerAuth, serverconfig::{logintype::LoginType, smtpconfig::SMTP}};

#[delegated_enum(extract_variants)]
pub(crate) enum Auth {
    SelfManaged { 
        dec: DecodingKey,
        enc: EncodingKey,
        dummy_hash: String,
        auth_db : toasty::Db,
        mailer: Mailer,
        base_url: Url,
    },
    //PolymerVCS(PolymerVCSAuth)
}

impl Auth {
    pub(crate) async fn new(current_dir: &PathBuf, login_type: &LoginType, smtp: &Option<SMTP>, base_url: &Url) -> Result<ServerAuth, anyhow::Error> {
        Ok(match login_type {
            // LoginType::PolymerVCS => {
            //     info!("PolymerVCS Auth initialized");  
            //     Auth::PolymerVCS {   
            //         client: reqwest::Client::new()
            //     } 
            // },
            LoginType::SelfManaged => Arc::new(Auth::SelfManaged(SelfManaged::new(current_dir, smtp, base_url).await?)),
        })
    }
}

#[delegate_impl]
impl IAuth for Auth {
    async fn authenticate(&self, bearer_token: &str) -> Result<(User, Session), anyhow::Error>;
    async fn authorize_create_commit(&self, access_token: &str) -> Result<User, anyhow::Error>;
    async fn authorize_edit_commit_message(&self, access_token: &str) -> Result<(), anyhow::Error>;
    async fn authorize_create_branch(&self, access_token: &str) -> Result<User, anyhow::Error>;
    async fn authorize_rename_branch(&self, access_token: &str) -> Result<(), anyhow::Error>;
    async fn authorize_delete_branch(&self, access_token: &str) -> Result<(), anyhow::Error>;
    async fn init(&self, email: String, password: String) -> Result<(), anyhow::Error>;
    async fn needs_init(&self) -> Result<bool, anyhow::Error>;
    async fn accept_invite(&self, token: String, password: String) -> Result<LoginSession, anyhow::Error>;
    async fn resend_invite(&self, access_token: &str, user_id: UserId) -> Result<(), anyhow::Error>;
    async fn signin(&self, email: String, password: String) -> Result<LoginSession, anyhow::Error>;
    async fn signout(&self, access_token: &str) -> Result<(), anyhow::Error>;
    async fn refresh(&self, refresh_token: &str, bearer_token: &str) -> Result<LoginSession, anyhow::Error>;
    async fn get_permissions(&self, access_token: &str, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Permission>, anyhow::Error>;
    async fn get_all_permissions(&self, access_token: &str) -> Result<Vec<Permission>, anyhow::Error>;
    async fn get_permissions_for_user(&self, access_token: &str, user_id: UserId) -> Result<HashSet<PermissionType>, anyhow::Error>;
    async fn get_permissions_for_all_users(&self, access_token: &str) -> Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error>;
    async fn get_permissions_for_all_roles(&self, access_token: &str) -> Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error>;
    async fn get_all_roles(&self, access_token: &str) -> Result<HashMap<RoleId, Role>, anyhow::Error>;
    async fn get_roles_for_all_users(&self, access_token: &str) ->Result<HashMap<UserId, Role>, anyhow::Error>;
    async fn get_roles_for_permission_types(&self, access_token: &str, permission_types: Vec<PermissionType>) -> Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error>;
    async fn set_role_permissions(&self, access_token: &str, role_id: RoleId, permission_types: HashSet<PermissionType>) -> Result<(RoleId, HashSet<PermissionType>), anyhow::Error>;
    async fn create_role(&self, access_token: &str, new_role: &str) -> Result<Role, anyhow::Error>;
    async fn rename_role(&self, access_token: &str, role_id: RoleId, name: String) -> Result<Role, anyhow::Error>;
    async fn delete_role(&self, access_token: &str, role_id: RoleId) -> Result<(), anyhow::Error>;
    async fn get_all_users(&self, access_token: &str) -> Result<Vec<User>, anyhow::Error>;
    async fn create_user(&self, access_token: &str, email: String, role_id: RoleId) -> Result<User, anyhow::Error>;
    async fn delete_user(&self, access_token: &str, user_id: UserId) -> Result<(), anyhow::Error>;
}