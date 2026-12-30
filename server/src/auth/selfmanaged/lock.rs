use common::{auth::{caller::Caller, permission::PermissionType}, db::user::UserId};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct ListLocks<S> { state: S }
struct ListLocksIsAuthenticated<'a> { auth: &'a SelfManaged }
struct ListLocksHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> ListLocks<ListLocksIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: ListLocksIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<ListLocks<ListLocksHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: ListLocksIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(ListLocks { state: ListLocksHasPermissionTo { auth, user } })
    }
}

impl<'a> ListLocks<ListLocksHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: ListLocksHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::ListLocks, &[PermissionType::LockList].into()).await?;
        Ok(())
    }
}

struct CreateLock<S> { state: S }
struct CreateLockIsAuthenticated<'a> { auth: &'a SelfManaged }
struct CreateLockHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> CreateLock<CreateLockIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: CreateLockIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<CreateLock<CreateLockHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: CreateLockIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(CreateLock { state: CreateLockHasPermissionTo { auth, user } })
    }
}

impl<'a> CreateLock<CreateLockHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: CreateLockHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::CreateLock, &[PermissionType::LockCreate].into()).await?;
        Ok(user)
    }
}

struct ReleaseLock<S> { state: S }
struct ReleaseLockIsAuthenticated<'a> { auth: &'a SelfManaged, created_by: Option<UserId> }
struct ReleaseLockHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, created_by: Option<UserId> }

impl<'a> ReleaseLock<ReleaseLockIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged, created_by: Option<UserId>) -> Self {
        Self { state: ReleaseLockIsAuthenticated { auth, created_by } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<ReleaseLock<ReleaseLockHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: ReleaseLockIsAuthenticated { auth, created_by } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(ReleaseLock { state: ReleaseLockHasPermissionTo { auth, user, created_by } })
    }
}

impl<'a> ReleaseLock<ReleaseLockHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: ReleaseLockHasPermissionTo { auth, user, created_by } } = self;
        auth.check_permission_to_any_or_own(&user.id, Operation::ReleaseLock, created_by.as_ref(), PermissionType::LockRelease, PermissionType::LockReleaseOwn).await?;
        Ok(user)
    }
}

impl SelfManaged {
    pub async fn authorize_list_locks(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        ListLocks::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_create_lock(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error> {
        CreateLock::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_release_lock(&self, bearer: &Authorization<Bearer>, created_by: Option<UserId>) -> Result<Caller, anyhow::Error> {
        ReleaseLock::new(&self, created_by)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}
