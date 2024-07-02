pub mod backend;
pub mod userpasswords;

use common::vcerror::VCError;
use native_db::{Database, Models};
use once_cell::sync::Lazy;
use userpasswords::UserPassword;

pub static AUTH_MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    
    models.define::<UserPassword>().unwrap();

    models
});

pub fn create_defaults(db: &Database) -> Result<(), VCError> {
    Ok(())   
}