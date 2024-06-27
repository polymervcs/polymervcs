use std::time::Duration;

use chrono::Utc;
use tokio::time::sleep;

use crate::{auth_db::usersession::UserSession, error::Error, Auth};

pub fn expire_previous(auth: Auth) -> Result<(), Error> {
    let r = auth.0.r_transaction()?;
    for user_session in r.scan().primary::<UserSession>()?.all() {
        expire_new(auth.clone(), user_session?.clone())
    };

    Ok(())
}

pub fn expire_new(auth: Auth, user_session: UserSession) {
    tokio::spawn(async move {
        let duration = match (user_session.expiration - Utc::now()).to_std() {
            Ok(duration) => duration,
            Err(_) => Duration::ZERO,
        };        
        sleep(duration).await;
        expire(auth, user_session).unwrap();
    });
}

fn expire(auth: Auth, user_session: UserSession) -> Result<(), Error> {
    let rw = auth.0.rw_transaction()?;
    rw.remove(user_session)?;
    rw.commit()?;

    Ok(())
}