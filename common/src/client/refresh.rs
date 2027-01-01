use serde::Serialize;
use tokio::sync::Mutex;

use crate::{auth::{CLIENT_REFRESH_CHECK_INTERVAL, loginsession::LoginSession, validation::serverurl::ServerUrl}, client::{sessionstore::{delete_session, load_session, save_session}, transport::{SendToServer, client}}, localconfig::localconfig::{GuiState, LocalConfig}, REQUEST_TIMEOUT};

// One refresh at a time: the server ends a session whose refresh token is used twice, so whoever comes second has to wait
// for the new one.
static REFRESHING: Mutex<()> = Mutex::const_new(());

/// Exchanges a refresh token (plus the access token it was issued alongside, which the
/// server matches it against) for a new `LoginSession`. Mirrors the request `post_refresh`
/// makes from the self-hosted admin GUI (see `server/src/uicomponents/hooks/useloginsessionrefresher.rs`),
/// but as a plain HTTP call so any signed-in client - GUI, cmd, or otherwise - can use it.
pub async fn refresh(server_url: &ServerUrl, access_token: &str, refresh_token: &str) -> Result<LoginSession, anyhow::Error> {
    #[derive(Serialize)]
    struct RefreshArgs {
        refresh_token: String,
    }

    Ok(client()
        .post(server_url.extend(&["api", "v1", "refresh"])?.extended_server_url)
        .timeout(REQUEST_TIMEOUT)
        .bearer_auth(access_token)
        .json(&RefreshArgs { refresh_token: refresh_token.to_owned() })
        .send_to_server().await?
        .error_for_status()?
        .json::<LoginSession>().await?)
}

/// Returns the caller's session for `server_url`, refreshing it first (and saving the
/// refreshed tokens back to the keyring) if the access token is at or near expiry.
///
/// The server rejects an already-expired access token outright rather than treating it as
/// refreshable (it needs to decode the token's claims to validate the refresh token against),
/// so this has to run ahead of expiry - reacting to a 401 from a protected route is too late.
pub async fn ensure_fresh_session(server_url: &ServerUrl) -> Result<LoginSession, anyhow::Error> {
    ensure_fresh_session_at(server_url, jiff::Timestamp::now()).await
}

/// [`ensure_fresh_session`] as if the time were `now`, so tests can choose how close to expiry the session is.
pub async fn ensure_fresh_session_at(server_url: &ServerUrl, now: jiff::Timestamp) -> Result<LoginSession, anyhow::Error> {
    let _refreshing = REFRESHING.lock().await;
    let Some(session) = load_session(server_url).await? else {
        return Err(anyhow::anyhow!("You are not signed in to {}", server_url));
    };

    if session.expires_at - CLIENT_REFRESH_CHECK_INTERVAL > now {
        return Ok(session);
    }

    match refresh(server_url, &session.access_token, &session.refresh_token).await {
        Ok(refreshed) => {
            save_session(server_url, &refreshed).await?;
            Ok(refreshed)
        },
        Err(err) => {
            // An expired/invalid/revoked refresh token means this session is unrecoverable -
            // drop it locally too so the caller gets a clean "sign in again" error instead of
            // repeatedly retrying a doomed refresh.
            if err.downcast_ref::<reqwest::Error>().and_then(reqwest::Error::status) == Some(reqwest::StatusCode::UNAUTHORIZED) {
                delete_session(server_url).await?;
                sign_out_gui(server_url)?;
                return Err(anyhow::anyhow!("Your session for {} has expired. Please sign in again.", server_url));
            }

            Err(err)
        },
    }
}

/// Sends the GUI back to sign in if it's signed in to `server_url`. The GUI watches the local config, but not the
/// keyring, so it wouldn't otherwise notice the session it shows is gone.
fn sign_out_gui(server_url: &ServerUrl) -> Result<(), anyhow::Error> {
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    if matches!(&local_config.gui_state, GuiState::SignedIn(signed_in) if signed_in.server_url == *server_url) {
        local_config.gui_state = GuiState::default();
        local_config.write(&LocalConfig::path())?;
    }
    Ok(())
}
