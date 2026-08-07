use std::path::PathBuf;

use common::auth::open_auth_db;

use crate::serverconfig::logintype::LoginType;

#[derive(Debug)]
pub(crate) enum Login {
    SelfManaged {
        db: toasty::Db,
    },
    PolymerVCS { 
        client: reqwest::Client,
    }
}

impl Login {
    pub(crate) async fn new(current_dir: &PathBuf, login_type: &LoginType) -> Result<Self, anyhow::Error> {
        Ok(match login_type {
            LoginType::SelfManaged => Login::SelfManaged { 
                db: open_auth_db(current_dir).await?  
            },
            LoginType::PolymerVCS => Login::PolymerVCS {
                client: reqwest::Client::new()
            },
        })
    }
}