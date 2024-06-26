use common::db::user::UserId;
use warp::{reject::{self, Rejection}, reply::{self, Reply}};

use crate::{error::Error, DB};

pub async fn create_workspace(args: (UserId, DB)) -> Result<impl Reply, Rejection> {
    let (user_id, db) = args;
    match create_workspace_impl(db) {
        Ok(_) => {
            Ok(reply::json(&"{}"))
        },
        Err(err) => Err(reject::custom(err))
    }
}

fn create_workspace_impl(db: DB) -> Result<(), Error> {
    Ok(())
}