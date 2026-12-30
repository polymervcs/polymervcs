//! Opening the auth database when the server starts: a new server makes it, and one started again opens it as it was.

use std::path::Path;

use common::testing::migrations::{check_migrates_unmigrated_db, check_migrations};

use super::*;

async fn roles(auth: &SelfManaged) -> Result<Vec<RoleId>, anyhow::Error> {
    let mut roles = Role::all().exec(&mut auth.auth_db.clone()).await?.into_iter().map(|role| role.id).collect::<Vec<_>>();
    roles.sort_by_key(|role| role.to_string());
    Ok(roles)
}

#[tokio::test]
async fn the_auth_migrations_match_the_models() -> Result<(), anyhow::Error> {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("toasty/auth");
    check_migrations(auth_models(), &dir, &AUTH_MIGRATIONS).await
}

#[tokio::test]
async fn an_auth_database_from_before_migrations_is_migrated() -> Result<(), anyhow::Error> {
    check_migrates_unmigrated_db(auth_models(), &AUTH_MIGRATIONS).await
}

/// A server started again in the same folder opens the auth database it made, with what was put in it.
#[tokio::test]
async fn a_server_started_again_opens_its_auth_database() -> Result<(), anyhow::Error> {
    let server_dir = tempfile::tempdir()?;
    let server_dir = server_dir.path().to_path_buf();
    let base_url = Url::parse("http://127.0.0.1")?;

    let first = SelfManaged::new(&server_dir, &None, &base_url, false, &Events::new()).await?;
    let made = roles(&first).await?;
    assert_eq!(made.len(), 2, "the admin and developer roles");
    drop(first);

    let again = SelfManaged::new(&server_dir, &None, &base_url, false, &Events::new()).await?;
    assert_eq!(roles(&again).await?, made);
    Ok(())
}
