use common::{db::repository::{Repository, RepositoryId}};

pub async fn touch_last_updated(db: &mut dyn toasty::Executor) -> Result<(), anyhow::Error> {
    Repository::update_by_repository_id(RepositoryId::default())
        .last_updated_time(jiff::Timestamp::now())
        .exec(db)
        .await?;

    Ok(())
}