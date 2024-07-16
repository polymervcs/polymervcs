pub mod backend;
pub mod userpasswords;

use std::sync::Arc;

use common::pvcserror::PVCSError;
use native_db::{Database, Models};
use once_cell::sync::Lazy;
use userpasswords::UserPassword;

pub struct AuthInner(pub native_db::Database<'static>);
pub type AuthWrapper = Arc<&'static AuthInner>;

pub static AUTH_MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    
    models.define::<UserPassword>().unwrap();

    models
});

pub fn create_defaults(_: &Database) -> Result<(), PVCSError> { Ok(()) }