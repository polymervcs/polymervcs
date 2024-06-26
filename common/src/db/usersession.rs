use std::sync::Arc;

use chrono::prelude::*;
use native_db::{native_db, Database, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};

use crate::db::user::UserId;

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 27, version = 1)]
#[native_db]
pub struct UserSession {
    #[primary_key]
    pub key: u128,
    #[secondary_key]
    pub user_id: UserId,    
    pub expiration: DateTime<Utc>
}

impl UserSession {
    pub fn get(db: Arc<&'static Database<'static>>, user_id: &UserId) -> Option<UserSession> {
        db.r_transaction().unwrap().get().secondary::<UserSession>(UserSessionKey::user_id, user_id).unwrap()
    }
}
