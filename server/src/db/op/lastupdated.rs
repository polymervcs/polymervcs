use common::{db::repository::{Repository, RepositoryId}, pvcserror::PVCSError};

pub async fn touch_last_updated(db: &mut dyn toasty::Executor) -> Result<(), PVCSError> {
    Repository::update_by_repository_id(RepositoryId::default())
        .last_updated_time(jiff::Timestamp::now())
        .exec(db)
        .await?;

    Ok(())
}