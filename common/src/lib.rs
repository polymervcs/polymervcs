pub mod vcerror;

pub mod client;
pub mod db;
pub mod ipc;
pub mod localconfig;
pub mod workspace;

use std::{fs, io, path::PathBuf};

use native_db::{Builder, Database, Models};

use crate::{db::MODELS, vcerror::VCError};

pub fn open<'a, F>(db_path: &PathBuf, models: &'a Models, create_defaults: F) -> Result<Database<'a>, VCError> 
    where F: FnOnce(&Database<'a>) -> Result<(), VCError> {
    let builder = Builder::new();
    if let Ok(db) = builder.open(&models, db_path) {
        return Ok(db)
    };

    let Some(parent) = db_path.parent() else {
        return Err(VCError::IOError(io::Error::new(io::ErrorKind::PermissionDenied, format!("Cannot create directory at {:?}", &db_path))));
    };

    fs::create_dir_all(parent)?;    
    match builder.create(&MODELS, db_path) {
        Ok(db) => {
            create_defaults(&db)?;
            Ok(db)
        },
        Err(err) => return Err(VCError::DBError(err)),
    }
}
