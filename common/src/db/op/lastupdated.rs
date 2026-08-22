use crate::{db::{repository::{Repository, RepositoryId}}, pvcserror::PVCSError};

pub async fn last_updated(db: &mut dyn toasty::Executor) -> Result<jiff::Timestamp, PVCSError> {
    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::default()).first().exec(db).await? else {
        return Err(PVCSError::RepositoryError("Could not read Repository table".to_owned()));
    };

    Ok(repository.last_updated_time)
}