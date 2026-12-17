//! Opening the auth database when the server starts: a new server makes it, and one started again opens it as it was.

use super::*;

async fn roles(auth: &SelfManaged) -> Result<Vec<RoleId>, anyhow::Error> {
    let mut roles = Role::all().exec(&mut auth.auth_db.clone()).await?.into_iter().map(|role| role.id).collect::<Vec<_>>();
    roles.sort_by_key(|role| role.to_string());
    Ok(roles)
}

/// A server started again in the same folder opens the auth database it made, with what was put in it. Its schema is
/// pushed only when the database is new, as pushing it again fails on the tables already there. (The second start used
/// to push it anyway and ignore the error, which also hid any failure to push it to a new database.)
#[tokio::test]
async fn a_server_started_again_opens_its_auth_database() -> Result<(), anyhow::Error> {
    let server_dir = tempfile::tempdir()?;
    let server_dir = server_dir.path().to_path_buf();
    let base_url = Url::parse("http://127.0.0.1")?;

    let first = SelfManaged::new(&server_dir, &None, &base_url).await?;
    let made = roles(&first).await?;
    assert_eq!(made.len(), 2, "the admin and developer roles");
    drop(first);

    let again = SelfManaged::new(&server_dir, &None, &base_url).await?;
    assert_eq!(roles(&again).await?, made);
    Ok(())
}
