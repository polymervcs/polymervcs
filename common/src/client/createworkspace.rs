use std::{env, path::PathBuf};

use url::Url;

use crate::{localconfig::cookiestore::cookie_store, vcerror::VCError};

#[derive(Debug, Clone)]
pub struct CreateWorkspaceArgs {
    pub name: String,
    pub repo_url: Url,
    pub dir: PathBuf
}

pub async fn create_workspace(args: CreateWorkspaceArgs) -> Result<(), VCError> {
    let (name, repo_url, dir) = (args.name, args.repo_url, args.dir);
    let db_path = dir.join(&name).join("vc.db");

    if db_path.try_exists()? {
        return Err(VCError::CommitError(format!("A version control repo already seems to exist at {}", &name)));
    }

    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;
    
    let db_snapshot = client.get(repo_url.as_str())
        .send()
        .await?
        .bytes()
        .await?;

    tokio::fs::create_dir_all(dir).await?; 
    Ok(tokio::fs::write(db_path, db_snapshot).await?)
}