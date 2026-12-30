use common::{auth::{caller::Caller, role::{Role, RoleId}, serviceuser::ServiceUser, validation::servicename::ServiceName}, db::user::UserId};
use dioxus::prelude::*;
use jiff::Timestamp;

use crate::auth::SelfManaged;

struct CreateServiceUser<S> { state: S }
struct CreateServiceUserNameIsAvailable<'a> { auth: &'a SelfManaged, created_by: Caller, name: ServiceName }
struct CreateServiceUserRoleExists<'a> { auth: &'a SelfManaged, created_by: Caller, name: ServiceName }
struct CreateServiceUserReady<'a> { auth: &'a SelfManaged, created_by: Caller, name: ServiceName, role: Role }

impl<'a> CreateServiceUser<CreateServiceUserNameIsAvailable<'a>> {
    pub fn new(auth: &'a SelfManaged, created_by: Caller, name: ServiceName) -> Self {
        Self { state: CreateServiceUserNameIsAvailable { auth, created_by, name } }
    }
    pub async fn check_name_is_available(self) -> Result<CreateServiceUser<CreateServiceUserRoleExists<'a>>, anyhow::Error> {
        let Self { state: CreateServiceUserNameIsAvailable { auth, created_by, name } } = self;
        let mut auth_db = auth.auth_db.clone();

        if ServiceUser::filter_by_name(name.clone()).first().exec(&mut auth_db).await?.is_some() {
            return Err(HttpError::new(StatusCode::CONFLICT, "A service user with that name already exists").into());
        }

        Ok(CreateServiceUser { state: CreateServiceUserRoleExists { auth, created_by, name } })
    }
}

impl<'a> CreateServiceUser<CreateServiceUserRoleExists<'a>> {
    pub async fn check_role_exists(self, role_id: RoleId) -> Result<CreateServiceUser<CreateServiceUserReady<'a>>, anyhow::Error> {
        let Self { state: CreateServiceUserRoleExists { auth, created_by, name } } = self;
        let mut auth_db = auth.auth_db.clone();

        let Some(role) = Role::filter_by_id(role_id).first().exec(&mut auth_db).await? else {
            return Err(HttpError::new(StatusCode::BAD_REQUEST, "That role no longer exists").into());
        };

        Ok(CreateServiceUser { state: CreateServiceUserReady { auth, created_by, name, role } })
    }
}

impl<'a> CreateServiceUser<CreateServiceUserReady<'a>> {
    pub async fn create_service_user(self) -> Result<ServiceUser, anyhow::Error> {
        let Self { state: CreateServiceUserReady { auth, created_by, name, role } } = self;
        let mut auth_db = auth.auth_db.clone();

        let now = Timestamp::now();
        let service_user = toasty::create!(ServiceUser {
            id: UserId::new(&now),
            name,
            role_id: role.id,
            created_at: now,
        }).exec(&mut auth_db).await?;

        info!("{} created the {} service user with the {} role", created_by.name, service_user.name, role.name);

        Ok(service_user)
    }
}

impl SelfManaged {
    /// Doesn't check that `created_by` has permission to.
    #[cfg_attr(not(test), expect(dead_code, reason = "no route makes service users yet"))]
    pub(crate) async fn create_service_user(&self, created_by: Caller, name: ServiceName, role_id: RoleId) -> Result<ServiceUser, anyhow::Error> {
        CreateServiceUser::new(self, created_by, name)
            .check_name_is_available().await?
            .check_role_exists(role_id).await?
            .create_service_user().await
    }
}
