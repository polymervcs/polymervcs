use common::db::{user::UserId, usersession::UserSession};
use warp::{filters::header::headers_cloned, http::header::HeaderMap, reject, Filter, Rejection};

use crate::{error::Error, with_db, DB};

const WORKSPACE_SESSION: &str = "workspace_session ";

pub fn with_auth(db: DB) -> impl Filter<Extract = ((UserId, DB),), Error = Rejection> + Clone {
    headers_cloned()
        .and(with_db(db.clone()))
        .and_then(authorize)
}

pub async fn authorize(headers: HeaderMap, db: DB) -> Result<(UserId, DB), Rejection> {
    match authorize_impl(headers, db.clone()) {
        Ok(user_id) => Ok((user_id, db.clone())),
        Err(err) => Err(reject::custom(err))
    }
}

fn authorize_impl(headers: HeaderMap, db: DB) -> Result<UserId, Error> {
    let header = match headers.get(WORKSPACE_SESSION) {
        Some(v) => v,
        None => return Err(Error::NoSessionHeaderError),
    };

    let session = u128::from_le_bytes(header.as_bytes().try_into().unwrap());
    let r = db.r_transaction()?;

    let Some(user_session) = r.get().primary::<UserSession>(session)? else {
        return Err(Error::SessionError);
    };

    Ok(user_session.user_id)
}