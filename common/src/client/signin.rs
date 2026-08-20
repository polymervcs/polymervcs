use serde::{Serialize, Deserialize};
use tracing::info;

use crate::{auth::{loginsession::LoginSession, validation::{email::Email, password::Password, serverurl::ServerUrl}}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(server_url: &ServerUrl, email: &Email, password: &Password) -> Result<LoginSession, PVCSError> {    
    #[derive(Debug, Serialize, Deserialize, PartialEq, Clone)]
    struct Signin {
        pub email: String,
        pub password: String,
    }
    
    let session = reqwest::Client::new()
        .post(format!("{}/api/v1/signin", server_url.server_url))
        .json(&Signin { email: email.email.clone(), password: password.password.clone() })
        .send().await?
        .json::<LoginSession>().await?;

    info!("Signed into {} as {}", &server_url.server_url, email.email);

    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(server_url.clone(), session.clone());
    let _ = config.write(&LocalConfig::path());
    
    Ok(session)
}