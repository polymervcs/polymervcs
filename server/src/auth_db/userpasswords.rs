use common::db::user::UserId;
use native_db::{native_db, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, PartialEq, Debug, Clone)]
#[native_model(id = 0, version = 1)]
#[native_db]
pub struct UserPassword {
    #[primary_key]
    pub user_id: UserId,
    pub hashed_password: String,
}
