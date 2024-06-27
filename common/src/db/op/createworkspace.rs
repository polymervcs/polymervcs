use std::path::PathBuf;

use url::Url;

use crate::{db::MODELS, localconfig::localconfig, vcerror::VCError};

use super::open::open;

pub async fn create_workspace(name: &str, dir: &PathBuf, repo_url: &Url) -> Result<(), VCError> {
    // let client = reqwest::Client::new();
    // let res = client.get(repo_url.as_str())
    //     .header("session", 0u128.to_string())
    //     .send()
    //     .await?;

    let dir = dir.join(name);
    let full_path = dir.join("vc.db");
    if full_path.try_exists()? {
        return Err(VCError::CommitError(format!("A version control repo already seems to exist at {}", &name)));
    }

    // let _db = open(&full_path, &MODELS)?;

    localconfig::ensure_exists(localconfig::path())?;
    let mut config = localconfig::read(&localconfig::path())?;
    config.workspaces.insert(dir);
    localconfig::write(&localconfig::path(), &config)?;

    Ok(())
}