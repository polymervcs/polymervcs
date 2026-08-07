use common::auth::auth_models;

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
    pub(crate) async fn new(login_type: &LoginType) -> Result<Self, anyhow::Error> {
        Ok(match login_type {
            LoginType::SelfManaged => Login::SelfManaged { 
                db: toasty::Db::builder()
                    .models(auth_models())
                    .connect("turso:./auth.db")
                    .await?
            },
            LoginType::PolymerVCS => Login::PolymerVCS {
                client: reqwest::Client::new()
            },
        })
    }
}