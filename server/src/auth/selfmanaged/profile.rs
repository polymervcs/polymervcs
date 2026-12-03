use common::auth::{session::Session, user::User, userprofile::UserProfile};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::auth::SelfManaged;

impl SelfManaged {
    pub(crate) async fn get_own_profile(&self, bearer: &Authorization<Bearer>) -> Result<UserProfile, anyhow::Error> {
        let (user, _) = self.authenticate(bearer).await?;
        let mut auth_db = self.auth_db.clone();

        let role = User::filter_by_id(user.id).role().first().exec(&mut auth_db).await?;

        let session_count = Session::filter(Session::fields().user_id().eq(user.id))
            .exec(&mut auth_db).await?
            .len();

        Ok(UserProfile { user, role, session_count })
    }
}
