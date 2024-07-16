pub mod pvcserror;

pub mod client;
pub mod db;
pub mod ipc;
pub mod localconfig;
pub mod workspace;

use std::{fs, io, path::PathBuf};

use native_db::{Builder, Database, Models};

use crate::pvcserror::PVCSError;

pub fn open<'a, F>(db_path: &PathBuf, models: &'a Models, create_defaults: F) -> Result<Database<'a>, PVCSError> 
    where F: FnOnce(&Database<'a>) -> Result<(), PVCSError> {
    let builder = Builder::new();
    if let Ok(db) = builder.open(&models, db_path) {
        return Ok(db)
    };

    let Some(parent) = db_path.parent() else {
        return Err(PVCSError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &db_path))));
    };

    fs::create_dir_all(parent)?;    
    match builder.create(&models, db_path) {
        Ok(db) => {
            create_defaults(&db)?;
            Ok(db)
        },
        Err(err) => return Err(PVCSError::DBError(err)),
    }
}
