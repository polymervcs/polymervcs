use uuid::Uuid;

use crate::db::uuidid::uuid_id;

uuid_id! {
    #[derive(Default)]
    pub struct UserId(pub Uuid);
}

impl UserId {
    /// No user: the creator of the branch the server makes when it sets up a repository.
    pub const NONE: UserId = UserId(Uuid::nil());
}
