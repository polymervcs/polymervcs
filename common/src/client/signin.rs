use tracing::info;

use crate::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl, wire::signin::Signin}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(server_url: &ServerUrl, signin: &Signin) -> Result<LoginSession, PVCSError> {
    let session = reqwest::Client::new()
        .post(format!("{}/api/v1/signin", server_url.server_url))
        .json(&signin)
        .send().await?
        .json::<LoginSession>().await?;

    info!("Signed into {} as {}", server_url.server_url, signin.email);

    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(session.user.id.clone(), session.clone());
    let _ = config.write(&LocalConfig::path());
    
    Ok(session)
}