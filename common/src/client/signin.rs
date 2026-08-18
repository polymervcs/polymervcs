use tracing::info;

use crate::{auth::{loginsession::LoginSession, serversignin::ServerSignin, signin::Signin}, localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signin(server_signin: &ServerSignin) -> Result<LoginSession, PVCSError> {
    let session = reqwest::Client::new()
        .post(format!("{}/api/v1/signin", server_signin.server_url))
        .json(&Signin { email: server_signin.email.clone(), password: server_signin.password.clone() })
        .send().await?
        .json::<LoginSession>().await?;

    info!("Signed into {} as {}", server_signin.server_url, server_signin.email);

    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(session.user.id.clone(), session.clone());
    let _ = config.write(&LocalConfig::path());
    
    Ok(session)
}