//! `db::op::revision::revision`, the repository revision a client database has synced up to, which the client compares
//! with the server's to tell whether it needs to sync.

use common::{
    db::{
        blobsize::BlobSize,
        op::revision::revision,
        repository::{Repository, RepositoryId},
    },
    testing::{TestRepo, Tree},
};
use uuid::Uuid;

#[tokio::test]
async fn a_new_repository_is_at_its_first_revision() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;

    assert_eq!(revision(&mut repo.db).await?, 1);
    Ok(())
}

#[tokio::test]
async fn it_is_the_repository_rows_revision() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    Repository::update_by_repository_id(RepositoryId::default())
        .revision(u64::MAX)
        .exec(&mut repo.db).await?;

    assert_eq!(revision(&mut repo.db).await?, u64::MAX);
    Ok(())
}

#[tokio::test]
async fn it_goes_up_with_each_write() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    let main = repo.main;
    let before = revision(&mut repo.db).await?;

    repo.commit(main, &Tree::new().file("a.txt", "a")).await?;
    let after_commit = revision(&mut repo.db).await?;
    let working_parent = repo.working_parent(main).await?;
    repo.branch("feature", working_parent).await?;
    let after_branch = revision(&mut repo.db).await?;

    assert!(before < after_commit && after_commit < after_branch, "{before}, {after_commit}, {after_branch}");
    Ok(())
}

#[tokio::test]
async fn a_database_without_a_repository_row_is_an_error() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    Repository::filter_by_repository_id(RepositoryId::default()).delete().exec(&mut repo.db).await?;

    let err = revision(&mut repo.db).await.unwrap_err();

    assert_eq!(err.to_string(), "Could not read Repository table");
    Ok(())
}

/// There's only ever one repository in a database, with the default ID; a row with any other ID isn't it.
#[tokio::test]
async fn a_repository_row_with_another_id_isnt_read() -> Result<(), anyhow::Error> {
    let mut repo = TestRepo::new().await?;
    Repository::filter_by_repository_id(RepositoryId::default()).delete().exec(&mut repo.db).await?;
    toasty::create!(Repository {
        repository_id: RepositoryId(Uuid::from_u128(1)),
        name: "Other",
        commit_count: 0,
        blob_size: BlobSize { min: 64, average: 256, max: 1024 },
        revision: 7,
        pruned_revision: 0,
    }).exec(&mut repo.db).await?;

    let err = revision(&mut repo.db).await.unwrap_err();

    assert_eq!(err.to_string(), "Could not read Repository table");
    Ok(())
}
