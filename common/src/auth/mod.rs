pub mod validation;

pub mod invitetoken;
pub mod loginsession;
pub mod permission;
pub mod refreshtoken;
pub mod requiredclaims;
pub mod role;
pub mod rolepermission;
pub mod session;
pub mod user;
pub mod userrole;

use std::{collections::{HashMap, HashSet}, future::Future, time::Duration};

use validator::ValidationError;
pub use zxcvbn::Score;
use zxcvbn::zxcvbn;

use crate::{auth::{loginsession::LoginSession, permission::{Permission, PermissionType}, role::{Role, RoleId}, session::Session, user::User}, db::user::UserId};

pub const REFRESH_TOKEN_TTL: Duration = Duration::from_hours(24);
pub const AUTH_TOKEN_TTL: Duration = Duration::from_hours(1);
pub const INVITE_TOKEN_TTL: Duration = Duration::from_hours(24 * 7);

pub const CLIENT_REFRESH_CHECK_INTERVAL: Duration = Duration::from_mins(5);

pub fn validate_password(password: &str) -> Result<(), ValidationError>{
    match get_password_strength(&password) {
        Score::Three | Score::Four => Ok(()),
        _ => Err(ValidationError::new("Password too weak")),
    }
}

pub fn get_password_strength(password: &str) -> Score {
    zxcvbn(&password, &[]).score()
}

pub trait IAuth {
    fn authenticate(&self, bearer_token: &str) -> impl Future<Output = Result<(User, Session), anyhow::Error>> + Send;
    fn authorize_create_commit(&self, access_token: &str) -> impl Future<Output = Result<User, anyhow::Error>> + Send;
    fn authorize_edit_commit_message(&self, access_token: &str) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_create_branch(&self, access_token: &str) -> impl Future<Output = Result<User, anyhow::Error>> + Send;
    fn authorize_rename_branch(&self, access_token: &str) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn authorize_delete_branch(&self, access_token: &str) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn init(&self, email: String, password: String) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn needs_init(&self) -> impl Future<Output = Result<bool, anyhow::Error>> + Send;
    fn accept_invite(&self, token: String, password: String) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn resend_invite(&self, access_token: &str, user_id: UserId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn signin(&self, email: String, password: String) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn signout(&self, access_token: &str) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn refresh(&self, refresh_token: &str, bearer_token: &str) -> impl Future<Output = Result<LoginSession, anyhow::Error>> + Send;
    fn get_permissions(&self, access_token: &str, permission_types: Vec<PermissionType>) -> impl Future<Output = Result<HashMap<PermissionType, Permission>, anyhow::Error>> + Send;
    fn get_all_permissions(&self, access_token: &str) -> impl Future<Output = Result<Vec<Permission>, anyhow::Error>> + Send;
    fn get_permissions_for_user(&self, access_token: &str, user_id: UserId) -> impl Future<Output = Result<HashSet<PermissionType>, anyhow::Error>> + Send;
    fn get_permissions_for_all_users(&self, access_token: &str) -> impl Future<Output = Result<HashMap<UserId, Vec<PermissionType>>, anyhow::Error>> + Send;
    fn get_permissions_for_all_roles(&self, access_token: &str) -> impl Future<Output = Result<HashMap<RoleId, HashSet<PermissionType>>, anyhow::Error>> + Send;
    fn get_all_roles(&self, access_token: &str) -> impl Future<Output = Result<HashMap<RoleId, Role>, anyhow::Error>> + Send;
    fn get_roles_for_all_users(&self, access_token: &str) -> impl Future<Output = Result<HashMap<UserId, Role>, anyhow::Error>> + Send;
    fn get_roles_for_permission_types(&self, access_token: &str, permission_types: Vec<PermissionType>) -> impl Future<Output = Result<HashMap<PermissionType, Vec<Role>>, anyhow::Error>> + Send;
    fn set_role_permissions(&self, access_token: &str, role_id: RoleId, permission_types: HashSet<PermissionType>) -> impl Future<Output = Result<(RoleId, HashSet<PermissionType>), anyhow::Error>> + Send;
    fn create_role(&self, access_token: &str, new_role: &str) -> impl Future<Output = Result<Role, anyhow::Error>> + Send;
    fn rename_role(&self, access_token: &str, role_id: RoleId, name: String) -> impl Future<Output = Result<Role, anyhow::Error>> + Send;
    fn delete_role(&self, access_token: &str, role_id: RoleId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
    fn get_all_users(&self, access_token: &str) -> impl Future<Output = Result<Vec<User>, anyhow::Error>> + Send;
    fn create_user(&self, access_token: &str, email: String, role_id: RoleId) -> impl Future<Output = Result<User, anyhow::Error>> + Send;
    fn delete_user(&self, access_token: &str, user_id: UserId) -> impl Future<Output = Result<(), anyhow::Error>> + Send;
}