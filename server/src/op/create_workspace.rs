use common::db::user::UserId;
use warp::{reject::{self, Rejection}, reply::{self, Reply}};

use crate::{error::Error, DB};

pub async fn create_workspace(user_id: UserId, db: DB) -> Result<impl warp::Reply, Rejection> {
    match create_workspace_impl(db) {
        Ok(_) => {
            Ok(reply::json(&"{}"))
        },
        Err(err) => Err(reject::custom(err))
    }
}

fn create_workspace_impl(db: DB) -> Result<(), Error> {
    let r = db.0.r_transaction()?;


    
    Ok(())
}