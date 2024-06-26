use std::{sync::Arc, time::Duration};

use chrono::Utc;
use common::db::onetomany::usersessions::UserSessions;
use native_db::Database;
use tokio::time::sleep;

use crate::error::Error;

pub fn expire_previous(db: Arc<&'static Database<'static>>) -> Result<(), Error> {
    let r = db.r_transaction()?;
    for user_session in r.scan().primary::<UserSessions>()?.all() {
        expire_new(db.clone(), user_session?.clone())
    };

    Ok(())
}

pub fn expire_new(db: Arc<&'static Database<'static>>, user_session: UserSessions) {
    tokio::spawn(async move {
        let duration = match (user_session.session.exp - Utc::now()).to_std() {
            Ok(duration) => duration,
            Err(_) => Duration::ZERO,
        };        
        sleep(duration).await;
        expire(db, user_session).unwrap();
    });
}

fn expire(db: Arc<&'static Database<'static>>, user_session: UserSessions) -> Result<(), Error> {
    let rw = db.rw_transaction()?;
    rw.remove(user_session)?;
    rw.commit()?;

    Ok(())
}