use native_db::Database;
use reqwest::multipart::{Form, Part};

use crate::{db::repository::Repository, localconfig::cookiestore::cookie_store, pvcserror::PVCSError, workspace::workspace::{Workspace, WorkspaceId}};

pub async fn branch<'a>(name: String, db: &Database<'a>, workspace_db: &Database<'a>) -> Result<(), PVCSError> {
    let Some(workspace) = workspace_db.r_transaction()?.get().primary::<Workspace>( WorkspaceId::default())? else {
        return Err(PVCSError::CommitError("Active workspace does not exist".to_owned()));
    };
    
    let Some(repository) = db.r_transaction()?.get().primary::<Repository>(workspace.repository_id)? else {
        return Err(PVCSError::FindError("Active workspace does not exist".to_owned()));
    };

    let client = reqwest::Client::builder()
        .cookie_provider(cookie_store())
        .build()?;

    let form = Form::new()
        .part("repository_id", Part::bytes(repository.repository_id.0.as_bytes().to_vec()))
        .part("name", Part::text(name))
        .part("working_branch_id", Part::bytes(workspace.working_branch_id.0.as_bytes().to_vec()));

    let res = client.post(workspace.repository_url.join("branch/").unwrap())
        .multipart(form)
        .send()
        .await?
        .error_for_status();

    match res {
        Ok(_) => Ok(()),    
        Err(err) => Err(PVCSError::ReqwestError(err)),
    }
}