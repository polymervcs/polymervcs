use axum::{debug_handler, routing::get, Json, Router};
use axum_extra::TypedHeader;
use common::{auth::user::User, pvcserror::PVCSError};
use headers::{authorization::Bearer, Authorization};

use crate::routes::protected::map_credentials_error;

pub fn user_router() -> Router<> {
    Router::new().route("/user", get(get_user))
}

#[debug_handler]
async fn get_user(TypedHeader(Authorization(bearer)): TypedHeader<Authorization<Bearer>>) -> Result<Json<User>, PVCSError> {
    Ok(Json(user(bearer.token()).await?))
}

pub async fn user(token: &str) -> Result<User, PVCSError>{
    Ok(reqwest::Client::new()
        .get("https://polymervcs.com/api/v1/user")
        .bearer_auth(token)
        .send().await?
        .error_for_status().map_err(map_credentials_error)?
        .json::<User>().await?)
}



