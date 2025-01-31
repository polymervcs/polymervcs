use std::path::PathBuf;

use native_db::Builder;

use crate::{db::{branch::Branch, MODELS}, pvcserror::PVCSError};

pub async fn get_branches(db_path: &PathBuf) -> Result<Vec<Branch>, PVCSError> {    
    let db = Builder::new().open(&MODELS, db_path)?;   
    let r = db.r_transaction()?;
    Ok(Branch::get_all(&r)?)
}