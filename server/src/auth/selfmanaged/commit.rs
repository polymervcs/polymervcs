use common::{auth::{caller::Caller, permission::PermissionType}, db::user::UserId};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct ListCommits<S> { state: S }
struct ListCommitsIsAuthenticated<'a> { auth: &'a SelfManaged }
struct ListCommitsHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> ListCommits<ListCommitsIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: ListCommitsIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<ListCommits<ListCommitsHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: ListCommitsIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(ListCommits { state: ListCommitsHasPermissionTo { auth, user } })
    }
}

impl<'a> ListCommits<ListCommitsHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: ListCommitsHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::ListCommits, &[PermissionType::CommitList].into()).await?;
        Ok(())
    }
}

struct CreateCommit<S> { state: S }
struct CreateCommitIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CreateCommitHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> CreateCommit<CreateCommitIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CreateCommitIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateCommit<CreateCommitHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: CreateCommitIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(CreateCommit { state: CreateCommitHasPermissionTo { auth, user } })
    }
}

impl<'a> CreateCommit<CreateCommitHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: CreateCommitHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::CreateCommit, &[PermissionType::CommitCreate].into()).await?;
        Ok(user)
    }
}

struct EditCommitMessage<S> { state: S }
struct EditCommitMessageIsAuthenticated<'a> { auth: &'a SelfManaged, created_by: Option<UserId> }
struct EditCommitMessageHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, created_by: Option<UserId> }

impl<'a> EditCommitMessage<EditCommitMessageIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, created_by: Option<UserId>) -> Self {
        Self { state: EditCommitMessageIsAuthenticated { auth, created_by } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<EditCommitMessage<EditCommitMessageHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: EditCommitMessageIsAuthenticated { auth, created_by } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(EditCommitMessage { state: EditCommitMessageHasPermissionTo { auth, user, created_by } })
    }
}

impl<'a> EditCommitMessage<EditCommitMessageHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: EditCommitMessageHasPermissionTo { auth, user, created_by } } = self;
        auth.check_permission_to_any_or_own(&user.id, Operation::EditCommitMessage, created_by.as_ref(), PermissionType::CommitEdit, PermissionType::CommitEditOwn).await?;
        Ok(user)
    }
}

struct DeleteCommit<S> { state: S }
struct DeleteCommitIsAuthenticated<'a> { auth: &'a SelfManaged, created_by: Option<UserId> }
struct DeleteCommitHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, created_by: Option<UserId> }

impl<'a> DeleteCommit<DeleteCommitIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, created_by: Option<UserId>) -> Self {
        Self { state: DeleteCommitIsAuthenticated { auth, created_by } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DeleteCommit<DeleteCommitHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: DeleteCommitIsAuthenticated { auth, created_by } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(DeleteCommit { state: DeleteCommitHasPermissionTo { auth, user, created_by } })
    }
}

impl<'a> DeleteCommit<DeleteCommitHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: DeleteCommitHasPermissionTo { auth, user, created_by } } = self;
        auth.check_permission_to_any_or_own(&user.id, Operation::DeleteCommit, created_by.as_ref(), PermissionType::CommitDelete, PermissionType::CommitDeleteOwn).await?;
        Ok(user)
    }
}

impl SelfManaged {
    pub async fn authorize_list_commits(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        ListCommits::new(self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_create_commit(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error> {
        CreateCommit::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_edit_commit_message(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error> {
        EditCommitMessage::new(&self, created_by)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_delete_commit(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error> {
        DeleteCommit::new(&self, created_by)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}