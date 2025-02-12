use native_db::Database;
use url::Url;

use crate::{client::lastupdated, db::op, pvcserror::PVCSError};

pub async fn should_update_db<'a>(server_url: &Url, bearer_token: &String, db: &Database<'a>) -> Result<bool, PVCSError> {
    let server_last_updated = lastupdated::last_updated(&server_url, &bearer_token).await?;
    let client_last_updated = op::lastupdated::last_updated(db)?;
    
    Ok(client_last_updated.0 < server_last_updated.0)
}