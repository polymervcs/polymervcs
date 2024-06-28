pub mod backend;
pub mod userpasswords;

use native_db::Models;
use once_cell::sync::Lazy;
use userpasswords::UserPassword;

pub static AUTH_MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    
    models.define::<UserPassword>().unwrap();

    models
});