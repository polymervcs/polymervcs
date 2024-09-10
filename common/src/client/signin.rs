use url::Url;

use crate::{auth::{session::Session, user::EmailAndPassword}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(server_url: &Url, email: &String, password: &String) -> Result<(), PVCSError> {
    let signin_url = server_url.join("signin").unwrap();
    let session = reqwest::Client::new()
        .post(signin_url.clone())
        .json(&EmailAndPassword { email: email.clone(), password: password.clone() })
        .send().await?
        .json::<Session>().await?;

    println!("Signed in as {}", email.to_string());

    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(signin_url.clone(), session.clone());
    config.last_session = Some((signin_url, session));
    let _ = config.write(&LocalConfig::path());
    
    Ok(())
}