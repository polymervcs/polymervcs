use common::db::user::UserId;
use warp::{
    filters::header::headers_cloned, http::HeaderMap, reject, Filter, Rejection
};
use crate::{auth_db::usersession::UserSession, error::Error, Auth};

const WORKSPACE_SESSION: &str = "workspace_session";

pub fn with_auth(auth: Auth) -> impl Filter<Extract = (UserId,), Error = Rejection> + Clone  {
    headers_cloned()
        .map(move |headers| { (headers, auth.clone()) })
        .and_then(with_auth_impl)
}

async fn with_auth_impl(args: (HeaderMap, Auth)) -> Result<(UserId), Rejection> {
    let (headers, auth) = args;
    
    let header = match headers.get(WORKSPACE_SESSION) {
        Some(v) => v,
        None => return Err(reject::custom(Error::NoSessionHeaderError)),
    };

    let session = u128::from_le_bytes(header.as_bytes().try_into().unwrap());
    let r = auth.0.r_transaction().unwrap();

    let Some(user_session) = r.get().primary::<UserSession>(session).unwrap() else {
        return Err(reject::custom(Error::SessionError));
    };

    Ok(user_session.user_id)
}
