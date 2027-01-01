use std::sync::OnceLock;

use secrecy::{ExposeSecret, SecretString};

use crate::{auth::{caller::Caller, servicetoken::SERVICE_TOKEN_PREFIX, validation::serverurl::ServerUrl}, client::{ServerErrorMessage, refresh::ensure_fresh_session, transport::{SendToServer, client}}, db::user::UserId, REQUEST_TIMEOUT};

static SERVICE_TOKEN: OnceLock<SecretString> = OnceLock::new();

/// Makes this process send `token` instead of using anyone's session, so it needs no keyring. Can only be called once.
pub fn use_service_token(token: &str) -> Result<(), anyhow::Error> {
    // CI secrets often end with a new line, which a header can't have
    let token = token.trim();
    if !token.starts_with(SERVICE_TOKEN_PREFIX) {
        return Err(anyhow::anyhow!("The service token is invalid: it should start with {SERVICE_TOKEN_PREFIX}"));
    }
    SERVICE_TOKEN.set(token.into()).map_err(|_| anyhow::anyhow!("This process already has a service token"))
}

pub async fn bearer_token(server_url: &ServerUrl) -> Result<String, anyhow::Error> {
    match SERVICE_TOKEN.get() {
        Some(token) => Ok(token.expose_secret().to_owned()),
        None => Ok(ensure_fresh_session(server_url).await?.access_token),
    }
}

/// The [`bearer_token`], and the ID of the user or service user it's for.
pub(crate) async fn bearer_token_and_user_id(server_url: &ServerUrl) -> Result<(String, UserId), anyhow::Error> {
    let Some(token) = SERVICE_TOKEN.get() else {
        let login_session = ensure_fresh_session(server_url).await?;
        return Ok((login_session.access_token, login_session.user.id));
    };
    let caller = get_caller(server_url, token).await?;
    Ok((token.expose_secret().to_owned(), caller.id))
}

async fn get_caller(server_url: &ServerUrl, token: &SecretString) -> Result<Caller, anyhow::Error> {
    Ok(client()
        .get(server_url.extend(&["api", "v1", "caller"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(token.expose_secret())
        .send_to_server().await?
        .error_for_status_with_message().await?
        .json::<Caller>().await?)
}
