pub mod backend;
pub mod userpasswords;
pub mod usersession;

use native_db::Models;
use once_cell::sync::Lazy;
use userpasswords::UserPassword;
use usersession::UserSession;

pub static AUTH_MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    
    models.define::<UserPassword>().unwrap();
    models.define::<UserSession>().unwrap();

    models
});