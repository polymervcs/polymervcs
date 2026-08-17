use std::marker::PhantomData;

use common::{auth::{IAuth, role::{ROLE_ADMIN_ID, Role}, session::Session, signin::Signin, user::User, userrole::UserRole, validate_password}, db::user::UserId};
use dioxus::{fullstack::HttpError, prelude::*};
use jiff::Timestamp;

use crate::auth::SelfManaged;

impl SelfManaged {
    pub(crate) async fn authenticate(&self, bearer_token: &str) -> Result<Option<(User, Session)>, anyhow::Error> {
        let claims = self.decode_claims(bearer_token)?;
        info!("decoded claims");

        let mut auth_db = self.auth_db.clone();

        let Some(session) = Session::filter_by_id(&claims.session_id).first().exec(&mut auth_db).await? else { 
            return Ok(None);
        };
        
        let Some(user) = User::filter_by_id(claims.user_id).first().exec(&mut auth_db).await? else {
            return Ok(None);
        };
        
        Ok(Some((user, session)))
    }
}