pub mod backend;
pub mod userpasswords;

use std::{fs, io, path::PathBuf, sync::Arc};

use common::pvcserror::PVCSError;
use native_db::{Builder, Database, Models};
use once_cell::sync::Lazy;
use userpasswords::UserPassword;

pub struct AuthInner(pub native_db::Database<'static>);
pub type AuthWrapper = Arc<&'static AuthInner>;

pub static AUTH_MODELS: Lazy<Models> = Lazy::new(|| {
    let mut models = Models::new();
    
    models.define::<UserPassword>().unwrap();

    models
});

pub fn open_auth<'a>(auth_db_path: &PathBuf) -> Result<Database<'a>, PVCSError> {
    let builder = Builder::new();
    if let Ok(db) = builder.open(&AUTH_MODELS, auth_db_path) {
        return Ok(db)
    };

    let Some(parent) = auth_db_path.parent() else {
        return Err(PVCSError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &auth_db_path))));
    };

    fs::create_dir_all(parent)?;    
    match builder.create(&AUTH_MODELS, auth_db_path) {
        Ok(db) => Ok(db),
        Err(err) => Err(PVCSError::DBError(err)),
    }
}
