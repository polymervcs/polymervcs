use common::auth::loginsession::LoginSession;
use crate::uicomponents::hooks::uselocalstorage::{UseLocalStorage, use_local_storage};

pub fn use_local_storage_login_session() -> UseLocalStorage<LoginSession> {
    use_local_storage("login_session".to_string(), None)
}