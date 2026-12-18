use crate::{db::{repository::{Repository, RepositoryId}}};

pub async fn revision(db: &mut dyn toasty::Executor) -> Result<u64, anyhow::Error> {
    let Some(repository) = Repository::filter_by_repository_id(RepositoryId::ONLY).first().exec(db).await? else {
        return Err(anyhow::anyhow!("Could not read Repository table"));
    };

    Ok(repository.revision)
}