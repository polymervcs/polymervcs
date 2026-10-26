use common::auth::{permission::PermissionType, user::User};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::auth::SelfManaged;

struct CreateCommit<S> { state: S }
struct CreateCommitIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CreateCommitHasPermissionTo<'a> { auth: &'a SelfManaged, user: User, }

impl<'a> CreateCommit<CreateCommitIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CreateCommitIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateCommit<CreateCommitHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: CreateCommitIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(CreateCommit { state: CreateCommitHasPermissionTo { auth, user } })
    }
}

impl<'a> CreateCommit<CreateCommitHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<User, anyhow::Error> {
        let Self { state: CreateCommitHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::CommitCreate].into()).await?;
        Ok(user)
    }
}

struct EditCommitMessage<S> { state: S }
struct EditCommitMessageIsAuthenticated<'a> { auth: &'a SelfManaged }
struct EditCommitMessageHasPermissionTo<'a> { auth: &'a SelfManaged, user: User, }

impl<'a> EditCommitMessage<EditCommitMessageIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: EditCommitMessageIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<EditCommitMessage<EditCommitMessageHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: EditCommitMessageIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(EditCommitMessage { state: EditCommitMessageHasPermissionTo { auth, user } })
    }
}

impl<'a> EditCommitMessage<EditCommitMessageHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: EditCommitMessageHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::CommitEdit].into()).await?;
        Ok(())
    }
}

struct DeleteCommit<S> { state: S }
struct DeleteCommitIsAuthenticated<'a> { auth: &'a SelfManaged }
struct DeleteCommitHasPermissionTo<'a> { auth: &'a SelfManaged, user: User, }

impl<'a> DeleteCommit<DeleteCommitIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: DeleteCommitIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DeleteCommit<DeleteCommitHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: DeleteCommitIsAuthenticated { auth } } = self;
        let (user, _) = auth.authenticate(bearer).await?;
        Ok(DeleteCommit { state: DeleteCommitHasPermissionTo { auth, user } })
    }
}

impl<'a> DeleteCommit<DeleteCommitHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: DeleteCommitHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, &[PermissionType::CommitDelete].into()).await?;
        Ok(())
    }
}

impl SelfManaged {
    pub async fn authorize_create_commit(&self, bearer: &Authorization<Bearer>) -> Result<User, anyhow::Error> {
        CreateCommit::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_edit_commit_message(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        EditCommitMessage::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_delete_commit(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        DeleteCommit::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}