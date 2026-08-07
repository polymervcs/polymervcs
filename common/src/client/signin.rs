use std::str::FromStr;

use uuid::Uuid;

use crate::{auth::{Signin, loginsession::LoginSession}, db::user::UserId, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(email: &String, password: &String) -> Result<LoginSession, PVCSError> {
    let session = reqwest::Client::new()
        .post("https://pvcscloud.com/api/v1/signin")
        .json(&Signin { email: email.clone(), password: password.clone() })
        .send().await?
        .json::<LoginSession>().await?;

    println!("Signed in as {}", email.to_string());

    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(session.user.id.clone(), session.clone());
    let _ = config.write(&LocalConfig::path());
    
    Ok(session)
}