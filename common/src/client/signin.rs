use serde::Serialize;
use dioxus::prelude::*;

use crate::{auth::{loginsession::LoginSession, validation::{email::Email, password::Password, serverurl::ServerUrl}}, client::{ServerErrorMessage, transport::{SendToServer, client}}, REQUEST_TIMEOUT};

pub async fn signin(server_url: &ServerUrl, email: &Email, password: &Password) -> Result<LoginSession, anyhow::Error> {    
    // Borrowed, so the password isn't copied out of its `SecretString`
    #[derive(Serialize)]
    struct Signin<'a> {
        email: &'a str,
        password: &'a str,
    }

    let signin_url = server_url.extend(&["api", "v1", "signin"])?;
    debug!("{}", signin_url.extended_server_url);

    let session = client()
        .post(signin_url.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .json(&Signin { email: email.as_str(), password: password.expose_secret() })
        .send_to_server().await?
        .error_for_status_with_message().await?
        .json::<LoginSession>().await?;

    info!("Signed into {server_url} as {email}");

    Ok(session)
}