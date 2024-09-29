use url::Url;

use crate::{auth::{session::Session, user::Signin}, localconfig::{localconfig::LocalConfig, repotype::RepoType}, pvcserror::PVCSError};

pub async fn signin(server_url: &Url, email: &String, password: &String) -> Result<(), PVCSError> {
    let repo = RepoType::from_url(server_url)?;
    
    let (repo_owner, repo_name) = match &repo {
        RepoType::PolymerVCSHosted { owner, name } => (Some(owner.clone()), Some(name.clone())),
        RepoType::Other(_) => (None, None),
    };

    let session = reqwest::Client::new()
        .post(parse_signin_url(&repo))
        .json(&Signin { email: email.clone(), password: password.clone(), repo_owner, repo_name })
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