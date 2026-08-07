use serde::{Deserialize, Serialize};
use uuid::Uuid;

use crate::db::user::UserId;

// See https://supabase.com/docs/guides/auth/jwt-fields

#[derive(Debug, Deserialize, Serialize)]
pub struct RequiredClaims {
    pub iss: String,
    pub aud: String,
    pub exp: i64,
    pub iat: i64,
    pub sub: UserId,
    pub role: String,
    pub aal: String,
    pub session_id: Uuid,
    pub email: String,
    pub phone: String,
    pub is_anonymous: bool
}