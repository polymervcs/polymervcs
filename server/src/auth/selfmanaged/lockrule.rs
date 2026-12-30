use common::auth::{caller::Caller, permission::PermissionType};
use dioxus::fullstack::headers::{Authorization, authorization::Bearer};

use crate::{auth::SelfManaged, events::operation::Operation};

struct ListLockRules<S> { state: S }
struct ListLockRulesIsAuthenticated<'a> { auth: &'a SelfManaged }
struct ListLockRulesHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> ListLockRules<ListLockRulesIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: ListLockRulesIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<ListLockRules<ListLockRulesHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: ListLockRulesIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(ListLockRules { state: ListLockRulesHasPermissionTo { auth, user } })
    }
}

impl<'a> ListLockRules<ListLockRulesHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<(), anyhow::Error> {
        let Self { state: ListLockRulesHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::ListLockRules, &[PermissionType::LockRuleList].into()).await?;
        Ok(())
    }
}

struct EditLockRules<S> { state: S }
struct EditLockRulesIsAuthenticated<'a> { auth: &'a SelfManaged }
struct EditLockRulesHasPermissionTo<'a> { auth: &'a SelfManaged, user: Caller, }

impl<'a> EditLockRules<EditLockRulesIsAuthenticated<'a>> {
    pub fn new(auth: &'a SelfManaged) -> Self {
        Self { state: EditLockRulesIsAuthenticated { auth } }
    }
    pub async fn check_is_authenticated(self, bearer: &Authorization<Bearer>) -> Result<EditLockRules<EditLockRulesHasPermissionTo<'a>>, anyhow::Error> {
        let Self { state: EditLockRulesIsAuthenticated { auth } } = self;
        let user = auth.authenticate(bearer).await?;
        Ok(EditLockRules { state: EditLockRulesHasPermissionTo { auth, user } })
    }
}

impl<'a> EditLockRules<EditLockRulesHasPermissionTo<'a>> {
    pub async fn check_has_permission_to(self) -> Result<Caller, anyhow::Error> {
        let Self { state: EditLockRulesHasPermissionTo { auth, user } } = self;
        auth.check_permission_to(&user.id, Operation::EditLockRules, &[PermissionType::LockRuleEdit].into()).await?;
        Ok(user)
    }
}

impl SelfManaged {
    pub async fn authorize_list_lock_rules(&self, bearer: &Authorization<Bearer>) -> Result<(), anyhow::Error> {
        ListLockRules::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }

    pub async fn authorize_edit_lock_rules(&self, bearer: &Authorization<Bearer>) -> Result<Caller, anyhow::Error> {
        EditLockRules::new(&self)
            .check_is_authenticated(bearer).await?
            .check_has_permission_to().await
    }
}
