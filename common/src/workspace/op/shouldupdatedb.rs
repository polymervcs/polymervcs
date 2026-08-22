use std::path::PathBuf;

use dioxus::prelude::*;

use crate::{auth::validation::serverurl::ServerUrl, client::lastupdated, db::op, open_db, pvcserror::PVCSError, workspace::op::downloaddb::download_db};

pub async fn open_and_update_db(repository_url: &ServerUrl, bearer_token: &String, workspace_dir: &PathBuf) -> Result<toasty::Db, PVCSError> {
    let mut db = open_db(&workspace_dir).await?;
    let db = if should_update_db(repository_url, &bearer_token, &mut db).await? {
        debug!("open_and_update_db(): Downloading updated database");
        download_db(&repository_url, &bearer_token, workspace_dir).await?;
        open_db(&workspace_dir).await?
    } else {
        debug!("open_and_update_db(): Skipping updating database");
        db
    };

    Ok(db)
}

async fn should_update_db(server_url: &ServerUrl, bearer_token: &String, db: &mut dyn toasty::Executor) -> Result<bool, PVCSError> {
    let server_last_updated = lastupdated::last_updated(&server_url, &bearer_token).await?;
    let client_last_updated = op::lastupdated::last_updated(db).await?;

    Ok(client_last_updated < server_last_updated)
}
