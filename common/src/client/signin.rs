use std::{collections::HashSet, str::FromStr};

use url::Url;
use uuid::Uuid;

use crate::{auth::{session::Session, user::Signin}, db::user::UserId, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(server_url: &Url, email: &String, password: &String) -> Result<Session, PVCSError> {
    let session = reqwest::Client::new()
        .post(server_url.join("api/v1/signin").unwrap())
        .json(&Signin { email: email.clone(), password: password.clone() })
        .send().await?
        .json::<Session>().await?;

    println!("Signed in as {}", email.to_string());

    let user_id = UserId(Uuid::from_str(&session.user.id).unwrap());
    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(user_id, session.clone());

    let mut servers = config.servers.remove(&user_id).unwrap_or(HashSet::<Url>::new());
    servers.insert(server_url.clone());
    config.servers.insert(user_id, servers);
    config.last_session = Some((server_url.clone(), user_id, session.clone()));
    let _ = config.write(&LocalConfig::path());
    
    Ok(session)
}