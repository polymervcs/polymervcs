use std::{collections::HashMap, path::Path};

use serde::de::DeserializeOwned;

use crate::{auth::{serviceuser::ServiceUser, user::User, validation::serverurl::ServerUrl}, client::{refresh::ensure_fresh_session, transport::{SendToServer, client}}, db::user::UserId, get_workspace, open_workspace_db, REQUEST_TIMEOUT};

pub async fn find_users(workspace_dir: &Path) -> Result<Vec<User>, anyhow::Error> {
    let (server_url, bearer_token) = server_and_token(workspace_dir).await?;
    get_list(&server_url, &bearer_token, "users").await
}

pub async fn find_user_names(workspace_dir: &Path) -> Result<HashMap<UserId, String>, anyhow::Error> {
    let (server_url, bearer_token) = server_and_token(workspace_dir).await?;
    let (users, service_users) = tokio::try_join!(
        get_list::<User>(&server_url, &bearer_token, "users"),
        get_list::<ServiceUser>(&server_url, &bearer_token, "serviceusers"),
    )?;

    Ok(users.into_iter().map(|user| (user.id, user.email))
        .chain(service_users.into_iter().map(|service_user| (service_user.id, service_user.name.into())))
        .collect())
}

async fn server_and_token(workspace_dir: &Path) -> Result<(ServerUrl, String), anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let server_url = get_workspace(&mut workspace_db).await?.server_url;
    let bearer_token = ensure_fresh_session(&server_url).await?.access_token;
    Ok((server_url, bearer_token))
}

async fn get_list<T: DeserializeOwned>(server_url: &ServerUrl, bearer_token: &str, list: &str) -> Result<Vec<T>, anyhow::Error> {
    Ok(client()
        .get(server_url.extend(&["api", "v1", list])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(bearer_token)
        .send_to_server().await?
        .error_for_status()?
        .json::<Vec<T>>().await?)
}
