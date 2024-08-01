use serde::{Deserialize, Serialize};
use url::Url;

use crate::{db::user::User, localconfig::{cookiestore::{cookie_store, save_cookies}, localconfig, serverconnection}, pvcserror::PVCSError};

#[derive(Debug, Deserialize, Serialize, Clone)]
pub struct LoginArgs {
    pub email: String,
    pub password: String,
}

pub async fn login(server_url: &Url, email: &String, password: &String) -> Result<(), PVCSError> {
    let cookie_store = cookie_store();
    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store.clone())
        .build()?;
    
    let login_url = server_url.join("login").unwrap();
    let res = client.post(login_url)
        .json(&LoginArgs { email: email.clone(), password: password.clone() })
        .send().await?;

    save_cookies(&cookie_store.lock().unwrap());

    println!("Logged in as {}", email.to_string());

    let res = match res.error_for_status() {
        Ok(res) => res,
        Err(err) => return Err(PVCSError::ReqwestError(err))
    };

    let server_connection = serverconnection::ServerConnection{
        server_url: server_url.clone(),
        user: res.json::<User>().await?
    };

    let mut config = localconfig::read(&localconfig::path()).unwrap();
    config.server_connections.insert(server_connection.clone());
    config.last_server_connection = Some(server_connection);
    let _ = localconfig::write(&localconfig::path(), &config);
    
    Ok(())
}