use url::Url;

use crate::pvcserror::PVCSError;

pub async fn logout(repo_url: &Url) -> Result<(), PVCSError> {   
    let logout_url = repo_url.join("logout").unwrap();
    let res = reqwest::Client::new()
        .get(logout_url)
        .send()
        .await?;

    println!("{}", &res.status());

    match res.error_for_status() {
        Ok(_) => Ok(()),
        Err(err) => Err(PVCSError::ReqwestError(err))
    }
}