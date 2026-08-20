use url::Url;
use validator::Validate;

use serde::{Deserialize, Serialize};

use crate::pvcserror::PVCSError;

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Validate, Clone, toasty::Embed)]
pub struct ServerUrl {
    #[validate(url)]
    pub server_url: String,
}

impl ServerUrl {
    pub fn to_url(&self) -> Result<Url, PVCSError>  {
        let _ = self.validate()?;
        Ok(Url::parse(&self.server_url)?)
    }

    pub fn extend<I>(&self, segments: I) -> Result<ExtendedServerUrl, PVCSError> where I: IntoIterator, I::Item: AsRef<str>, {
        let mut url = self.to_url()?;
        url.path_segments_mut().unwrap().pop_if_empty().extend(segments);
        Ok(ExtendedServerUrl { extended_server_url: url.to_string()})        
    }
}

#[derive(Debug, Serialize, Deserialize, PartialEq, Eq, Hash, Clone)]
pub struct ExtendedServerUrl {
    pub extended_server_url: String,
}