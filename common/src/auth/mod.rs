pub mod loginsession;
pub mod refreshtoken;
pub mod requiredclaims;

use std::{error::Error, path::PathBuf, time::Duration};

use jiff::Timestamp;
use path_slash::PathBufExt;
use serde::{Deserialize, Serialize};
use toasty_driver_turso::Turso;
use uuid::Uuid;

use crate::{AUTH_DB_PATH, AUTH_DIR, DB_DIR, DB_PATH, PVCS_ROOT_DIR, db::user::UserId, pvcserror::PVCSError};

pub const REFRESH_TOKEN_TTL: Duration = Duration::from_hours(24);
pub const AUTH_TOKEN_TTL: Duration = Duration::from_hours(1);
pub const PRIVATE_KEY_FILE: &str = "private_key.pem";
pub const PUBLIC_KEY_FILE: &str = "public_key.pem";


pub fn auth_models() -> toasty::ModelSet {
    toasty::models!(
        User,
        Session,
    )
}

#[derive(Debug, Serialize, Deserialize, Clone)]
pub struct Signin {
    pub email: String,
    pub password: String,
}

#[derive(Debug, Default, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
#[table = "selfmanagedusers"]
pub struct User {
    #[key]
    pub id: UserId,
    pub aud: String,
    pub role: String,
    #[index]
    pub email: String,
    pub encrypted_password: String,
    pub email_confirmed_at: Option<String>,
    pub confirmed_at: Option<String>,
    pub last_sign_in_at: Option<String>,
    pub created_at: String,
    pub updated_at: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, toasty::Model)]
pub struct Session {
    #[key]
    pub id: Uuid,
    pub user_id: Uuid,
    pub created_at: Option<Timestamp>,
    pub updated_at: Option<Timestamp>,
    pub factor_id: Option<Uuid>,
    pub aal: Option<String>,
    pub refreshed_at: Option<Timestamp>,
}

pub async fn open_auth_db(current_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {    
    tokio::fs::create_dir_all(auth_db_dir(current_dir)).await?;
    let db = toasty::Db::builder()
        .models(auth_models())
        .build(Turso::file(auth_db_path(current_dir)).concurrent_writes())
        .await?;
    let _ = db.push_schema().await;
    Ok(db)
}

pub fn auth_db_dir(current_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(current_dir.join(PVCS_ROOT_DIR).join(AUTH_DIR).to_slash_lossy()))
}

pub fn auth_db_path(current_dir: &PathBuf) -> PathBuf {
    PathBuf::from(String::from(current_dir.join(PVCS_ROOT_DIR).join(AUTH_DIR).join(AUTH_DB_PATH).to_slash_lossy()))
}