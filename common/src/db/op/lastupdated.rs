use crate::{db::{datetime::DateTime, repository::{Repository, RepositoryId}}, pvcserror::PVCSError};

pub async fn last_updated(db: &mut dyn toasty::Executor) -> Result<DateTime, PVCSError> {
    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(db).await? else {
        return Err(PVCSError::RepositoryError("Could not read Repository table".to_owned()));
    };

    Ok(repository.last_updated_time)
}

// toasty has no equivalent to native_db's reactive db.watch() feature, so callers must
// explicitly bump this after any write that should be visible to `last_updated`-based
// client sync checks (see workspace::op::shouldupdatedb).
pub async fn touch_last_updated(db: &mut dyn toasty::Executor) -> Result<(), PVCSError> {
    Repository::update_by_repository_id(RepositoryId::default())
        .last_updated_time(DateTime(jiff::Timestamp::now()))
        .exec(db)
        .await?;

    Ok(())
}
