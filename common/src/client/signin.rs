use std::str::FromStr;

use uuid::Uuid;

use crate::{auth::{session::Session, user::Signin}, db::user::UserId, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(email: &String, password: &String) -> Result<Session, PVCSError> {
    let session = reqwest::Client::new()
        .post("https://polymervcs.com/api/v1/signin")
        .json(&Signin { email: email.clone(), password: password.clone() })
        .send().await?
        .json::<Session>().await?;

    println!("Signed in as {}", email.to_string());

    let user_id = UserId(Uuid::from_str(&session.user.id).unwrap());
    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(user_id, session.clone());
    let _ = config.write(&LocalConfig::path());
    
    Ok(session)
}