use common::{auth::{caller::Caller, permission::PermissionType}, db::user::UserId};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct CreateBranch<S> { state: S }
struct CreateBranchIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CreateBranchHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> CreateBranch<CreateBranchIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CreateBranchIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateBranch<CreateBranchHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: CreateBranchIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(CreateBranch { state: CreateBranchHasPermissionTo { auth, user } })
    }
}

impl<'a> CreateBranch<CreateBranchHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: CreateBranchHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::CreateBranch, &[PermissionType::BranchCreate].into()).await?;
        Ok(user)
    }
}

struct RenameBranch<S> { state: S }
struct RenameBranchIsAuthenticated<'a> { auth: &'a SelfManaged, created_by: Option<UserId> }
struct RenameBranchHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, created_by: Option<UserId> }

impl<'a> RenameBranch<RenameBranchIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, created_by: Option<UserId>) -> Self {
        Self { state: RenameBranchIsAuthenticated { auth, created_by } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<RenameBranch<RenameBranchHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: RenameBranchIsAuthenticated { auth, created_by } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(RenameBranch { state: RenameBranchHasPermissionTo { auth, user, created_by } })
    }
}

impl<'a> RenameBranch<RenameBranchHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: RenameBranchHasPermissionTo { auth, user, created_by } } = self;
        auth.check_permission_to_any_or_own(&user.id, Operation::RenameBranch, created_by.as_ref(), PermissionType::BranchEdit, PermissionType::BranchEditOwn).await?;
        Ok(user)
    }
}

struct DeleteBranch<S> { state: S }
struct DeleteBranchIsAuthenticated<'a> { auth: &'a SelfManaged, created_by: Option<UserId> }
struct DeleteBranchHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, created_by: Option<UserId> }

impl<'a> DeleteBranch<DeleteBranchIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, created_by: Option<UserId>) -> Self {
        Self { state: DeleteBranchIsAuthenticated { auth, created_by } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<DeleteBranch<DeleteBranchHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: DeleteBranchIsAuthenticated { auth, created_by } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(DeleteBranch { state: DeleteBranchHasPermissionTo { auth, user, created_by } })
    }
}

impl<'a> DeleteBranch<DeleteBranchHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: DeleteBranchHasPermissionTo { auth, user, created_by } } = self;
        auth.check_permission_to_any_or_own(&user.id, Operation::DeleteBranch, created_by.as_ref(), PermissionType::BranchDelete, PermissionType::BranchDeleteOwn).await?;
        Ok(user)
    }
}

impl SelfManaged {
    pub async fn authorize_create_branch(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error> {
        CreateBranch::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_rename_branch(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error> {
        RenameBranch::new(&self, created_by)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_delete_branch(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error> {
        DeleteBranch::new(&self, created_by)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}
