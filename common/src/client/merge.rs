use native_db::Database;

use crate::{db::op::merge::MergeArgs, localconfig::cookiestore::cookie_store, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

pub async fn merge<'a>(name: String, workspace_db: &Database<'a>) -> Result<(), PVCSError> {
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::CommitError("Active workspace does not exist".to_owned()));
    };

    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;

    let res = client.post(workspace.repository_url.join("merge/").unwrap())
        .json(&MergeArgs { branch_name: name, working_parent: workspace.working_parent.clone() })
        .send()
        .await?
        .error_for_status();

    match res {
        Ok(_) => Ok(()),    
        Err(err) => Err(PVCSError::ReqwestError(err)),
    }
}