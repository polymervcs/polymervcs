use std::str::FromStr;

use url::Url;
use uuid::Uuid;

use crate::{auth::{session::Session, user::EmailAndPassword}, db::user::UserId, localconfig::{localconfig, serverconnection}, pvcserror::PVCSError};

pub async fn signin(server_url: &Url, email: &String, password: &String) -> Result<(), PVCSError> {
    let signin_url = server_url.join("signin").unwrap();
    let session = reqwest::Client::new()
        .post(signin_url)
        .json(&EmailAndPassword { email: email.clone(), password: password.clone() })
        .send().await?
        .json::<Session>().await?;

    println!("Signed in as {}", email.to_string());

    let server_connection = serverconnection::ServerConnection{
        server_url: server_url.clone(),
        email: email.clone(),
        user_id: UserId(Uuid::from_str(&session.user.id).unwrap()),
    };

    let mut config = localconfig::read(&localconfig::path()).unwrap();
    config.server_connections.insert(server_connection.clone());
    config.last_server_connection = Some(server_connection);
    let _ = localconfig::write(&localconfig::path(), &config);
    
    Ok(())
}