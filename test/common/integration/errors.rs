//! Errors that callers pick out of an `anyhow::Error` to handle on their own: a locked keyring, and a switch refused
//! because of pending changes.

use anyhow::Context;
use common::{
    client::{sessionstore::KeyringLocked, switch::{SwitchHasPendingChangesError, switch, switch_to_branch_name}},
    db::onetomany::branchparents::Parent,
    testing::{TestWorkspace, Tree},
    workspace::op::pending::refresh_pending,
};

/// An error type that wraps a `KeyringLocked` and reports it as its `source`.
#[derive(Debug)]
struct Wrapper(KeyringLocked);

impl std::fmt::Display for Wrapper {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Failed to read the session")
    }
}

impl std::error::Error for Wrapper {
    fn source(&self) -> Option<&(dyn std::error::Error + 'static)> {
        Some(&self.0)
    }
}

#[test]
fn a_keyring_locked_error_is_caused_by_a_locked_keyring() {
    assert!(KeyringLocked::caused(&KeyringLocked.into()));
}

#[test]
fn a_keyring_locked_error_with_context_is_caused_by_a_locked_keyring() {
    let err = Err::<(), _>(KeyringLocked).context("Failed to load your session").unwrap_err();
    assert!(KeyringLocked::caused(&err));
}

#[test]
fn a_keyring_locked_error_with_context_twice_is_caused_by_a_locked_keyring() {
    let err = Err::<(), _>(KeyringLocked).context("Failed to load your session").context("Failed to sync").unwrap_err();
    assert!(KeyringLocked::caused(&err));
}

#[test]
fn an_error_whose_source_is_a_keyring_locked_error_is_caused_by_a_locked_keyring() {
    let err = anyhow::Error::new(Wrapper(KeyringLocked)).context("Failed to sync");
    assert!(KeyringLocked::caused(&err));
}

// `.context(KeyringLocked)` used not to count: `chain` only sees the context wrapper, not what it holds.
#[test]
fn an_error_with_keyring_locked_as_its_context_is_caused_by_a_locked_keyring() {
    let err = Err::<(), _>(std::io::Error::other("D-Bus said no")).context(KeyringLocked).unwrap_err();
    assert!(KeyringLocked::caused(&err));
}

#[test]
fn an_error_with_keyring_locked_as_an_inner_context_is_caused_by_a_locked_keyring() {
    let err = Err::<(), _>(std::io::Error::other("D-Bus said no")).context(KeyringLocked).context("Failed to sync").unwrap_err();
    assert!(KeyringLocked::caused(&err));
}

#[test]
fn other_errors_are_not_caused_by_a_locked_keyring() {
    assert!(!KeyringLocked::caused(&anyhow::anyhow!("Please unlock your Keyring and try again")));
    let err = Err::<(), _>(std::io::Error::other("D-Bus said no")).context("Failed to load your session").unwrap_err();
    assert!(!KeyringLocked::caused(&err));
}

#[test]
fn a_keyring_locked_error_asks_for_the_keyring_to_be_unlocked() {
    assert_eq!(KeyringLocked.to_string(), "Please unlock your Keyring and try again");
}

/// A workspace on `main` with `a.txt` changed and pending.
async fn workspace_with_a_pending_change() -> Result<TestWorkspace, anyhow::Error> {
    let ws = TestWorkspace::with_tree(&Tree::new().file("a.txt", "a")).await?;
    ws.write("a.txt", "changed")?;
    refresh_pending(&ws.dir).await?;
    assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
    Ok(ws)
}

// Refused before anything needs the server or a session, so neither is set up.
#[tokio::test]
async fn switching_to_a_commit_with_pending_changes_is_refused_with_its_own_error() -> Result<(), anyhow::Error> {
    let mut ws = workspace_with_a_pending_change().await?;
    let commit = ws.working_commit().await?.unwrap();

    let err = switch(&Parent::Commit(commit), &ws.dir).await.unwrap_err();
    assert!(err.downcast_ref::<SwitchHasPendingChangesError>().is_some(), "{err:#}");
    assert_eq!(err.to_string(), "Cannot switch while the workspace has pending changes");
    assert_eq!(ws.pending().await?, ["a.txt: Changed"]);
    Ok(())
}

#[tokio::test]
async fn switching_to_a_branch_by_name_with_pending_changes_is_refused_with_its_own_error() -> Result<(), anyhow::Error> {
    let ws = workspace_with_a_pending_change().await?;

    let err = switch_to_branch_name("main", &ws.dir).await.unwrap_err();
    assert!(err.downcast_ref::<SwitchHasPendingChangesError>().is_some(), "{err:#}");
    Ok(())
}

#[test]
fn a_switch_refused_for_pending_changes_is_still_found_under_context() {
    let err = Err::<(), _>(SwitchHasPendingChangesError).context("Failed to switch to main").unwrap_err();
    assert!(err.downcast_ref::<SwitchHasPendingChangesError>().is_some());
    assert!(err.chain().any(|cause| cause.is::<SwitchHasPendingChangesError>()));
}
