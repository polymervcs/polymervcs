use url::Url;

use crate::{auth::{session::Session, user::EmailAndPassword}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(server_url: &Url, email: &String, password: &String) -> Result<(), PVCSError> {
    let session = reqwest::Client::new()
        .post(server_url.join("signin").unwrap())
        .json(&EmailAndPassword { email: email.clone(), password: password.clone() })
        .send().await?
        .json::<Session>().await?;

    println!("Signed in as {}", email.to_string());

    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(server_url.clone(), session.clone());
    config.last_session = Some((server_url.clone(), session));
    let _ = config.write(&LocalConfig::path());
    
    Ok(())
}