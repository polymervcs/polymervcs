//! Keeps each server's `LoginSession` in the OS' keyring, never in the local config.
//!
//! The keyring is picked once per process:
//! - macOS: the Keychain
//! - Windows: the Credential Manager
//! - Linux: the Secret Service (GNOME Keyring, KWallet, ...) when one is running, otherwise the
//!   kernel's keyutils keyring, which keeps sessions until the next reboot
//!
//! Where none of these can be opened, or the platform has none, every call returns an error.
//!
//! A locked Secret Service would ask to be unlocked with a dialog, which can't be answered over SSH. So instead,
//! calls fail with [`KeyringLocked`], and anyone listening with [`subscribe_keyring_locked`] is told.

#[cfg(feature = "keyring")]
use std::sync::{Arc, OnceLock};

#[cfg(feature = "keyring")]
use anyhow::Context;
#[cfg(feature = "keyring")]
use keyring_core::{CredentialStore, Entry};

use crate::auth::{loginsession::LoginSession, validation::serverurl::ServerUrl};

/// The keyring sessions are kept in is locked, and needs unlocking before trying again.
#[derive(Debug)]
pub struct KeyringLocked;

impl std::fmt::Display for KeyringLocked {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Please unlock your Keyring and try again")
    }
}

impl std::error::Error for KeyringLocked {}

impl KeyringLocked {
    /// Whether `err`, or anything that caused it, is a `KeyringLocked`.
    pub fn caused(err: &anyhow::Error) -> bool {
        err.downcast_ref::<KeyringLocked>().is_some() || err.chain().any(|cause| cause.is::<KeyringLocked>())
    }
}

/// Notified each time a call finds the keyring locked. The GUI listens, since its calls are made, and their errors
/// handled, in many places.
static KEYRING_LOCKED: std::sync::LazyLock<tokio::sync::watch::Sender<()>> = std::sync::LazyLock::new(|| tokio::sync::watch::Sender::new(()));

/// Its `changed()` resolves each time a call finds the keyring locked.
pub fn subscribe_keyring_locked() -> tokio::sync::watch::Receiver<()> {
    KEYRING_LOCKED.subscribe()
}

/// The keyring service sessions are filed under. Each server's session is its own entry, named by its `ServerUrl`.
#[cfg(feature = "keyring")]
pub(crate) const SERVICE: &str = "PolymerVCS";

#[cfg(feature = "keyring")]
struct Keyring {
    store: Arc<CredentialStore>,
    /// Only the Secret Service can be locked
    #[cfg_attr(not(target_os = "linux"), allow(dead_code))]
    is_secret_service: bool,
}

/// Opened the first time it's needed. Tests set it first, with `use_store_for_tests`.
#[cfg(feature = "keyring")]
static KEYRING: OnceLock<Result<Keyring, String>> = OnceLock::new();

/// Makes this process keep sessions in `store` instead of the OS' keyring, so a test never touches the real one.
/// `store` is never locked.
///
/// Fails when the keyring was already set or opened. It's set once per process, which suits nextest, since it runs
/// each test in its own process. Tests use `testing::TestHome` rather than calling this directly.
#[cfg(all(feature = "keyring", any(test, feature = "test-util")))]
pub fn use_store_for_tests(store: Arc<CredentialStore>) -> Result<(), anyhow::Error> {
    KEYRING.set(Ok(Keyring { store, is_secret_service: false }))
        .map_err(|_| anyhow::anyhow!("The keyring was already set or opened in this process"))
}

#[cfg(not(all(feature = "keyring", any(target_os = "macos", target_os = "windows", target_os = "linux"))))]
const NO_KEYRING: &str = "This platform has no keyring to keep your session in";

#[cfg(all(feature = "keyring", target_os = "macos"))]
fn open_keyring() -> Result<Keyring, String> {
    let store = apple_native_keyring_store::keychain::Store::new()
        .map_err(|err| format!("Couldn't open the macOS Keychain to keep your session in: {err}"))?;
    Ok(Keyring { store, is_secret_service: false })
}

#[cfg(all(feature = "keyring", target_os = "windows"))]
fn open_keyring() -> Result<Keyring, String> {
    let store = windows_native_keyring_store::Store::new()
        .map_err(|err| format!("Couldn't open the Windows Credential Manager to keep your session in: {err}"))?;
    Ok(Keyring { store, is_secret_service: false })
}

#[cfg(all(feature = "keyring", target_os = "linux"))]
fn open_keyring() -> Result<Keyring, String> {
    // Opening the Secret Service connects to it, so this fails when none is running, like over SSH or in CI.
    let secret_service_err = match zbus_secret_service_keyring_store::Store::new() {
        Ok(store) => return Ok(Keyring { store, is_secret_service: true }),
        Err(err) => err,
    };
    match linux_keyutils_keyring_store::Store::new() {
        Ok(store) => {
            dioxus::logger::tracing::warn!("No Secret Service is available ({secret_service_err}), so your session is kept in the kernel keyring until the next reboot");
            Ok(Keyring { store, is_secret_service: false })
        },
        Err(keyutils_err) => Err(format!(
            "No keyring is available to keep your session in. The Secret Service failed: {secret_service_err}. The kernel keyring failed: {keyutils_err}"
        )),
    }
}

#[cfg(all(feature = "keyring", not(any(target_os = "macos", target_os = "windows", target_os = "linux"))))]
fn open_keyring() -> Result<Keyring, String> {
    Err(NO_KEYRING.to_owned())
}

/// Whether the Secret Service's default collection, which the store saves sessions in, is locked.
/// Checked before every use, since it can be locked again at any time.
#[cfg(all(feature = "keyring", target_os = "linux"))]
fn is_locked() -> bool {
    use secret_service::{EncryptionType, blocking::SecretService};

    // Whether it's locked is public, so this needs no encryption. When it can't be told, the store's own errors say why.
    let locked = SecretService::connect(EncryptionType::Plain)
        .and_then(|ss| ss.get_default_collection()?.is_locked());
    matches!(locked, Ok(true))
}

#[cfg(feature = "keyring")]
fn entry(server_url: &ServerUrl) -> Result<Entry, anyhow::Error> {
    let keyring = KEYRING.get_or_init(open_keyring).as_ref().map_err(|err| anyhow::anyhow!("{err}"))?;
    #[cfg(target_os = "linux")]
    if keyring.is_secret_service && is_locked() {
        KEYRING_LOCKED.send_modify(|()| {});
        return Err(KeyringLocked.into());
    }
    Entry::new_in_store(&keyring.store, SERVICE, &server_url.server_url)
        .with_context(|| format!("Failed to find your session for {} in the keyring", server_url.server_url))
}

/// Returns the session saved for `server_url`, or `None` when there isn't one.
pub(crate) fn load_session_blocking(server_url: &ServerUrl) -> Result<Option<LoginSession>, anyhow::Error> {
    #[cfg(feature = "keyring")]
    {
        let secret = match entry(server_url)?.get_secret() {
            Ok(secret) => secret,
            Err(keyring_core::Error::NoEntry) => return Ok(None),
            Err(err) => return Err(err).with_context(|| format!("Failed to read your session for {} from the keyring", server_url.server_url)),
        };
        let session = serde_json::from_slice(&secret)
            .with_context(|| format!("Your saved session for {} couldn't be read. Please sign in again.", server_url.server_url))?;
        Ok(Some(session))
    }
    #[cfg(not(feature = "keyring"))]
    {
        let _ = server_url;
        Err(anyhow::anyhow!(NO_KEYRING))
    }
}

/// Saves `session` for `server_url`, replacing any session already saved for it.
pub(crate) fn save_session_blocking(server_url: &ServerUrl, session: &LoginSession) -> Result<(), anyhow::Error> {
    #[cfg(feature = "keyring")]
    {
        // Saved as bytes, since Windows stores text as UTF-16, halving the 2560 bytes an entry can hold.
        let secret = serde_json::to_vec(session)?;
        entry(server_url)?
            .set_secret(&secret)
            .with_context(|| format!("Failed to save your session for {} in the keyring", server_url.server_url))
    }
    #[cfg(not(feature = "keyring"))]
    {
        let _ = (server_url, session);
        Err(anyhow::anyhow!(NO_KEYRING))
    }
}

/// Removes the session saved for `server_url`. Succeeds when there wasn't one.
pub(crate) fn delete_session_blocking(server_url: &ServerUrl) -> Result<(), anyhow::Error> {
    #[cfg(feature = "keyring")]
    {
        match entry(server_url)?.delete_credential() {
            Ok(()) | Err(keyring_core::Error::NoEntry) => Ok(()),
            Err(err) => Err(err).with_context(|| format!("Failed to remove your session for {} from the keyring", server_url.server_url)),
        }
    }
    #[cfg(not(feature = "keyring"))]
    {
        let _ = server_url;
        Err(anyhow::anyhow!(NO_KEYRING))
    }
}

// Keyring calls block, sometimes on a D-Bus round trip or an unlock prompt, so async callers run them off the runtime's threads.

pub async fn load_session(server_url: &ServerUrl) -> Result<Option<LoginSession>, anyhow::Error> {
    let server_url = server_url.clone();
    tokio::task::spawn_blocking(move || load_session_blocking(&server_url)).await?
}

pub async fn save_session(server_url: &ServerUrl, session: &LoginSession) -> Result<(), anyhow::Error> {
    let (server_url, session) = (server_url.clone(), session.clone());
    tokio::task::spawn_blocking(move || save_session_blocking(&server_url, &session)).await?
}

pub async fn delete_session(server_url: &ServerUrl) -> Result<(), anyhow::Error> {
    let server_url = server_url.clone();
    tokio::task::spawn_blocking(move || delete_session_blocking(&server_url)).await?
}

