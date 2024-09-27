use url::Url;

use crate::{auth::{session::Session, user::EmailAndPassword}, localconfig::{localconfig::LocalConfig, repotype::RepoType}, pvcserror::PVCSError};

pub async fn signin(server_url: &Url, email: &String, password: &String) -> Result<(), PVCSError> {
    let repo = RepoType::from_url(server_url)?;
    
    let session = reqwest::Client::new()
        .post(parse_signin_url(&repo))
        .json(&EmailAndPassword { email: email.clone(), password: password.clone() })
        .send().await?
        .json::<Session>().await?;

    println!("Signed in as {}", email.to_string());

    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    config.sessions.insert(repo.clone(), session.clone());
    config.last_session = Some((repo.clone(), session));
    let _ = config.write(&LocalConfig::path());
    
    Ok(())
}

fn parse_signin_url(repo: &RepoType) -> Url {
    match repo {
        RepoType::PolymerVCSHosted { owner: _, name: _ } => Url::parse("https://polymervcs.com/api/v1/signin").unwrap(),
        RepoType::Other(url) => url.join("api/v1/signin").unwrap()
    }
}