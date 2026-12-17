//! `TestHome`, which stands in for what the client keeps outside workspaces: the local config
//! (`~/.pvcs/config.json`) and the sessions in the OS' keyring.
//!
//! [`TestHome::install`] points [`LocalConfig::path`] at a temporary folder and the session store
//! (`client::sessionstore`) at a mock keyring, for the rest of the process. Then the client functions that read the
//! config or a session (`signout`, `ensure_fresh_session`, `run_merge_tool`, the diff tools...) can be tested without
//! touching the real ones.
//!
//! Both are set once per process, before anything reads the config or a session, so a test installs one `TestHome`
//! before doing anything else. That needs each test in its own process, as nextest runs them. `cargo test` runs tests as
//! threads of one process, where every install after the first fails.
//!
//! ```
//! use common::{
//!     auth::{loginsession::LoginSession, validation::serverurl::ServerUrl},
//!     client::{sessionstore::{load_session, save_session}, signout::signout},
//!     localconfig::localconfig::GuiState,
//!     testing::TestHome,
//! };
//!
//! # async fn example() -> Result<(), anyhow::Error> {
//! let home = TestHome::install()?;
//! let server_url = ServerUrl::try_new("127.0.0.1:1")?;
//! save_session(&server_url, &LoginSession::default()).await?;
//! signout(&server_url).await?;
//! assert_eq!(load_session(&server_url).await?, None);
//! assert_eq!(home.config()?.gui_state, GuiState::SignedOut);
//! # Ok(())
//! # }
//! ```

use std::{path::PathBuf, sync::Arc};

use anyhow::anyhow;
use keyring_core::{CredentialStore, Entry, mock};
use tempfile::TempDir;

use crate::{
    PVCS_ROOT_DIR,
    auth::validation::serverurl::ServerUrl,
    client::sessionstore::{SERVICE, use_store_for_tests},
    localconfig::localconfig::LocalConfig,
};

/// The local config and the session keyring, in a temporary folder and a mock keyring that are deleted when the fixture
/// is dropped. The process keeps using them until it exits.
pub struct TestHome {
    /// The path [`LocalConfig::path`] returns: `.pvcs/config.json` in the temporary folder. The file isn't there until
    /// something reads or writes the config.
    pub config_path: PathBuf,
    /// The mock keyring sessions are kept in. It's never locked.
    store: Arc<CredentialStore>,
    _temp_dir: TempDir,
}

impl TestHome {
    /// Makes this process keep its local config in a new temporary folder, and its sessions in a new mock keyring.
    ///
    /// Fails when the config's path or the keyring was already set or used in this process, which includes a
    /// `TestHome` already being installed.
    pub fn install() -> Result<Self, anyhow::Error> {
        let temp_dir = tempfile::tempdir()?;
        // Laid out like the real config, `~/.pvcs/config.json`, so the folder is new too
        let config_path = temp_dir.path().join(PVCS_ROOT_DIR).join("config.json");
        let store: Arc<CredentialStore> = mock::Store::new()?;
        LocalConfig::use_path_for_tests(config_path.clone())?;
        use_store_for_tests(store.clone())?;
        Ok(Self { config_path, store, _temp_dir: temp_dir })
    }

    /// Reads the local config the way the client does, so a missing one is written with the defaults first.
    pub fn config(&self) -> Result<LocalConfig, anyhow::Error> {
        LocalConfig::read(&self.config_path)
    }

    /// Replaces the local config with `config`.
    pub fn write_config(&self, config: &LocalConfig) -> Result<(), anyhow::Error> {
        config.write(&self.config_path)
    }

    /// The bytes saved as the session for `server_url`, or `None` when none is saved.
    pub fn secret(&self, server_url: &ServerUrl) -> Result<Option<Vec<u8>>, anyhow::Error> {
        self.with_credential(server_url, |credential| credential.secret.clone())
    }

    /// Saves `secret` as the session for `server_url`, as is: for example a session that can't be read.
    pub fn set_secret(&self, server_url: &ServerUrl, secret: &[u8]) -> Result<(), anyhow::Error> {
        self.with_credential(server_url, |credential| credential.secret = Some(secret.to_vec()))
    }

    /// Makes the next keyring call for `server_url`'s session (a load, save or delete) fail with `err`, and change
    /// nothing. The calls after it work again.
    pub fn fail_next(&self, server_url: &ServerUrl, err: keyring_core::Error) -> Result<(), anyhow::Error> {
        self.with_credential(server_url, |credential| credential.error = Some(err))
    }

    /// Runs `f` on the mock credential the session store uses for `server_url`. Changing its data directly, rather than
    /// through an `Entry`'s methods, leaves an error set by [`fail_next`](Self::fail_next) for the session store.
    fn with_credential<T>(&self, server_url: &ServerUrl, f: impl FnOnce(&mut mock::CredData) -> T) -> Result<T, anyhow::Error> {
        // The mock store gives every entry with the same service and user the same credential, as a real keyring does
        let entry = Entry::new_in_store(&self.store, SERVICE, server_url.as_str())?;
        let credential = entry.as_any().downcast_ref::<mock::Cred>().ok_or_else(|| anyhow!("The keyring isn't a mock"))?;
        let mut data = credential.inner.lock().map_err(|_| anyhow!("A test panicked while changing a mock credential"))?;
        Ok(f(data.get_mut()))
    }
}

#[cfg(test)]
mod tests {
    use crate::{
        auth::{loginsession::LoginSession, validation::serverurl::ServerUrl},
        client::sessionstore::{delete_session, load_session, save_session, use_store_for_tests},
        localconfig::{localconfig::{GuiState, LocalConfig, SignedInState}, mergetool::MergeTool},
        testing::workspace::TEST_SERVER_URL,
    };

    use super::TestHome;

    fn server_url() -> ServerUrl {
        ServerUrl::try_new(TEST_SERVER_URL).unwrap()
    }

    fn session() -> LoginSession {
        LoginSession {
            access_token: "access".to_owned(),
            token_type: "Bearer".to_owned(),
            refresh_token: "refresh".to_owned(),
            ..LoginSession::default()
        }
    }

    #[test]
    fn the_local_config_is_kept_in_the_temp_folder() -> Result<(), anyhow::Error> {
        let home = TestHome::install()?;
        assert_eq!(LocalConfig::path(), home.config_path);
        assert!(home.config_path.ends_with(".pvcs/config.json"));
        assert!(!home.config_path.exists());

        // Reading it the way the client does writes the defaults first
        assert_eq!(LocalConfig::read(&LocalConfig::path())?, LocalConfig::default());
        assert!(home.config_path.is_file());

        let config = LocalConfig {
            gui_state: GuiState::SignedIn(SignedInState { server_url: server_url(), gui_view: Default::default() }),
            merge_tool: Some(MergeTool::Meld),
            ..LocalConfig::default()
        };
        home.write_config(&config)?;
        assert_eq!(LocalConfig::read(&LocalConfig::path())?, config);
        assert_eq!(home.config()?, config);
        Ok(())
    }

    #[tokio::test]
    async fn sessions_are_kept_in_the_mock_keyring() -> Result<(), anyhow::Error> {
        let home = TestHome::install()?;
        let other_server_url = ServerUrl::try_new("127.0.0.1:2")?;
        assert_eq!(load_session(&server_url()).await?, None);

        save_session(&server_url(), &session()).await?;
        assert_eq!(home.secret(&server_url())?, Some(serde_json::to_vec(&session())?));
        assert_eq!(load_session(&server_url()).await?, Some(session()));
        assert_eq!(home.secret(&other_server_url)?, None);
        assert_eq!(load_session(&other_server_url).await?, None);

        delete_session(&server_url()).await?;
        assert_eq!(home.secret(&server_url())?, None);
        assert_eq!(load_session(&server_url()).await?, None);
        // Deleting a session that isn't there succeeds
        delete_session(&server_url()).await?;
        Ok(())
    }

    #[tokio::test]
    async fn fail_next_fails_only_the_next_call() -> Result<(), anyhow::Error> {
        let home = TestHome::install()?;
        save_session(&server_url(), &session()).await?;

        home.fail_next(&server_url(), keyring_core::Error::NoStorageAccess("the mock is locked".into()))?;
        // Looking at the credential doesn't use up the error
        assert!(home.secret(&server_url())?.is_some());
        let err = load_session(&server_url()).await.unwrap_err();
        assert_eq!(err.to_string(), "Failed to read your session for 127.0.0.1:1 from the keyring");
        assert!(matches!(err.downcast_ref(), Some(keyring_core::Error::NoStorageAccess(_))));

        assert_eq!(load_session(&server_url()).await?, Some(session()));
        Ok(())
    }

    #[tokio::test]
    async fn a_failed_save_changes_nothing() -> Result<(), anyhow::Error> {
        let home = TestHome::install()?;
        save_session(&server_url(), &session()).await?;

        home.fail_next(&server_url(), keyring_core::Error::PlatformFailure("the mock failed".into()))?;
        let refreshed = LoginSession { access_token: "refreshed".to_owned(), ..session() };
        let err = save_session(&server_url(), &refreshed).await.unwrap_err();
        assert_eq!(err.to_string(), "Failed to save your session for 127.0.0.1:1 in the keyring");
        assert!(matches!(err.downcast_ref(), Some(keyring_core::Error::PlatformFailure(_))));

        assert_eq!(load_session(&server_url()).await?, Some(session()));
        Ok(())
    }

    #[tokio::test]
    async fn set_secret_saves_bytes_as_they_are() -> Result<(), anyhow::Error> {
        let home = TestHome::install()?;
        home.set_secret(&server_url(), b"not a session")?;
        let err = load_session(&server_url()).await.unwrap_err();
        assert_eq!(err.to_string(), "Your saved session for 127.0.0.1:1 couldn't be read. Please sign in again.");
        Ok(())
    }

    #[tokio::test]
    async fn installing_twice_fails() -> Result<(), anyhow::Error> {
        let home = TestHome::install()?;
        let err = TestHome::install().err().unwrap();
        assert_eq!(err.to_string(), "The local config's path was already set or used in this process");
        let err = use_store_for_tests(keyring_core::mock::Store::new()?).unwrap_err();
        assert_eq!(err.to_string(), "The keyring was already set or opened in this process");

        // The first one is still used
        assert_eq!(LocalConfig::path(), home.config_path);
        save_session(&server_url(), &session()).await?;
        assert!(home.secret(&server_url())?.is_some());
        Ok(())
    }

    #[test]
    fn installing_after_the_config_was_used_fails() {
        // Only works out the path, which reads nothing
        let real_path = LocalConfig::path();
        let err = TestHome::install().err().unwrap();
        assert_eq!(err.to_string(), "The local config's path was already set or used in this process");
        assert_eq!(LocalConfig::path(), real_path);
    }
}
