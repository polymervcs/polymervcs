//! Branch names the server refuses: `create_branch` and `rename_branch` refuse a name that's empty or holds a `/`
//! (`Branch::validate_name`), with a 400 and the reason, before changing anything or publishing an event.

use common::{
    db::repository::{Repository, RepositoryId},
    testing::TestRepo,
};
use tokio::sync::broadcast::error::TryRecvError;

use super::*;

const EMPTY: &str = "Enter a branch name";
const SLASH: &str = "Branch names can't contain /, which separates the names in a full name like main/feature";

/// Names refused, with the reason.
const REFUSED: [(&str, &str); 6] = [("", EMPTY), ("/", SLASH), ("a/b", SLASH), ("a/", SLASH), ("/a", SLASH), ("main/feature", SLASH)];

/// Names taken, a `/` being the only character refused.
const TAKEN: [&str; 6] = ["feature", "with space", " ", "a.b", "a\\b", "ünïcode"];

fn user(repo: &TestRepo) -> User {
    User { id: repo.user_id, ..User::default() }
}

async fn revision(repo: &mut TestRepo) -> Result<u64, anyhow::Error> {
    Ok(Repository::get_by_repository_id(&mut repo.db, RepositoryId::ONLY).await?.revision)
}

async fn names(repo: &mut TestRepo) -> Result<Vec<String>, anyhow::Error> {
    let mut names = Branch::all().exec(&mut repo.db).await?.into_iter().map(|branch| branch.name).collect::<Vec<_>>();
    names.sort();
    Ok(names)
}

/// Checks `err` is a 400 with `reason` as its message.
fn assert_bad_request(err: &anyhow::Error, reason: &str) {
    let http = err.downcast_ref::<HttpError>().unwrap_or_else(|| panic!("Not an HttpError: {err:#}"));
    assert_eq!(http.status, StatusCode::BAD_REQUEST);
    assert_eq!(http.message.as_deref(), Some(reason));
}

#[tokio::test]
async fn create_refuses_an_empty_name_or_one_with_a_slash() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let user = user(&repo);
    let events = Events::new();
    let mut listener = events.subscribe();
    let revision_before = revision(&mut repo).await?;

    for (name, reason) in REFUSED {
        let err = create_branch(&mut repo.db, &events, user.clone(), name.to_owned(), Parent::Branch(main)).await.unwrap_err();
        assert_bad_request(&err, reason);
    }

    assert_eq!(listener.try_recv().unwrap_err(), TryRecvError::Empty, "an event was published");
    assert_eq!(names(&mut repo).await?, ["main"]);
    assert_eq!(revision(&mut repo).await?, revision_before);
    Ok(())
}

#[tokio::test]
async fn create_takes_any_other_name() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let user = user(&repo);

    for name in TAKEN {
        create_branch(&mut repo.db, &Events::new(), user.clone(), name.to_owned(), Parent::Branch(main)).await?;
    }

    let mut expected = TAKEN.iter().chain(&["main"]).map(|name| name.to_string()).collect::<Vec<_>>();
    expected.sort();
    assert_eq!(names(&mut repo).await?, expected);
    Ok(())
}

#[tokio::test]
async fn rename_refuses_an_empty_name_or_one_with_a_slash() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let feature = repo.branch("feature", Parent::Branch(main)).await?;
    let user_id = repo.user_id;
    let events = Events::new();
    let mut listener = events.subscribe();
    let revision_before = revision(&mut repo).await?;

    for branch_id in [main, feature] {
        for (name, reason) in REFUSED {
            let err = rename_branch(&mut repo.db, &events, user_id, branch_id, name.to_owned()).await.unwrap_err();
            assert_bad_request(&err, reason);
        }
    }

    assert_eq!(listener.try_recv().unwrap_err(), TryRecvError::Empty, "an event was published");
    assert_eq!(names(&mut repo).await?, ["feature", "main"]);
    assert_eq!(revision(&mut repo).await?, revision_before);
    Ok(())
}

#[tokio::test]
async fn rename_takes_any_other_name() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let feature = repo.branch("feature", Parent::Branch(repo.main)).await?;
    let user_id = repo.user_id;

    for name in TAKEN {
        rename_branch(&mut repo.db, &Events::new(), user_id, feature, name.to_owned()).await?;
        let mut expected = [name, "main"];
        expected.sort();
        assert_eq!(names(&mut repo).await?, expected);
    }
    Ok(())
}
