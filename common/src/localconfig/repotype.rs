use serde::{Deserialize, Serialize};
use url::Url;

use crate::pvcserror::PVCSError;

#[derive(Debug, Clone, Serialize, Deserialize, PartialEq, Eq, Hash)]
pub enum RepoType {
    PolymerVCSHosted{ owner: String, name: String, },
    Other(Url),
}

impl RepoType {
    pub fn get_url(&self) -> Url {
        match self {
            RepoType::PolymerVCSHosted { owner, name,} => Url::parse(&format!("https://polymervcs.com/{owner}/{name}")).expect("Could not parse polymervcs.com url"),
            RepoType::Other(url) => url.clone(),
        }
    }

    pub async fn get_server_url(&self, token: &String) -> Result<Url, PVCSError> {
        match self {
            RepoType::PolymerVCSHosted { owner, name,} => {
                let url = reqwest::Client::new()
                    .get(Url::parse(&format!("https://polymervcs.com/{owner}/{name}"))?)
                    .bearer_auth(token)
                    .send().await?
                    .json::<String>().await?;
                
                Ok(Url::parse(&url)?)
            },
            RepoType::Other(url) => Ok(url.clone()),
        }
    }

    pub fn from_url(url: &Url) -> Result<Self, PVCSError> {
        let Some(domain) = url.domain() else {
            return Ok(RepoType::Other(url.clone()))
        };

        if domain != "polymervcs.com" {
            return Ok(RepoType::Other(url.clone()))
        }

        let mut path_segments = url.path_segments().ok_or_else(|| PVCSError::PolymerVCSUrlError("malformed polymervcs.com url".to_owned()))?;
        let Some(owner) = path_segments.next() else { 
            return Err(PVCSError::PolymerVCSUrlError("malformed polymervcs.com url: owner not found".to_owned()));
        };
        let Some(name) = path_segments.next() else { 
            return Err(PVCSError::PolymerVCSUrlError("malformed polymervcs.com url: repo name not found".to_owned()));
        };

        Ok(RepoType::PolymerVCSHosted { owner: owner.to_owned(), name: name.to_owned() })
    }
}

impl ToString for RepoType {
    fn to_string(&self) -> String {
        match self {
            RepoType::PolymerVCSHosted { owner, name } => format!("polmervcs.com/{}/{}", owner, name),
            RepoType::Other(url) => url.to_string(),
        }
    }
}