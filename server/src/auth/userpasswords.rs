use axum_login::AuthUser;
use common::db::user::UserId;
use native_db::{native_db, Database, ToKey};
use native_model::{native_model, Model};
use serde::{Deserialize, Serialize};

#[derive(Serialize, Deserialize, PartialEq, Clone)]
#[native_model(id = 0, version = 1)]
#[native_db]
pub struct UserPassword {
    #[primary_key]
    pub user_id: UserId,
    pub hashed_password: String,
}

impl UserPassword {
    pub fn get(db: &Database, user_id: &UserId) -> Option<UserPassword> {
        db.r_transaction().unwrap().get().primary::<UserPassword>(user_id).unwrap()
    }
}

// Implement `Debug` manually to avoid accidentally logging password hash.
impl std::fmt::Debug for UserPassword {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("UserPassword")
            .field("user_id", &self.user_id)
            .field("hashed_password", &"[REDACTED]")
            .finish()
    }
}

impl AuthUser for UserPassword {
    type Id = UserId;

    fn id(&self) -> Self::Id {
        self.user_id
    }

    fn session_auth_hash(&self) -> &[u8] {
        &self.hashed_password.as_bytes()
    }
}
