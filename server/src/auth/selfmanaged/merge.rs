use common::auth::{permission::PermissionType, user::User};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct StartMerge<S> { state: S }
struct StartMergeIsAuthenticated<'a> { auth: &'a SelfManaged }
struct StartMergeHasPermissionTo<'a> { auth: &'a SelfManaged, user: User, }

impl<'a> StartMerge<StartMergeIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: StartMergeIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<StartMerge<StartMergeHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: StartMergeIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(StartMerge { state: StartMergeHasPermissionTo { auth, user } })
    }
}

impl<'a> StartMerge<StartMergeHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: StartMergeHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::StartMerge, &[PermissionType::MergeStart].into()).await?;
        Ok(())
    }
}

struct CommitMerge<S> { state: S }
struct CommitMergeIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CommitMergeHasPermissionTo<'a> { auth: &'a SelfManaged, user: User, }

impl<'a> CommitMerge<CommitMergeIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CommitMergeIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CommitMerge<CommitMergeHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: CommitMergeIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(CommitMerge { state: CommitMergeHasPermissionTo { auth, user } })
    }
}

impl<'a> CommitMerge<CommitMergeHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: CommitMergeHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::CommitMerge, &[PermissionType::Merge].into()).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_start_merge(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        StartMerge::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_commit_merge(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        CommitMerge::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}


