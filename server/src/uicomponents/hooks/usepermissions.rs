use common::auth::permission::PermissionType;
use dioxus::prelude::*;

use crate::api::protected::permissions::get_permissions;

pub fn use_permissions() -> Resource<Vec<PermissionType>> {
    use_resource(move || async move {
        get_permissions().await.unwrap_or_default()
    })
}
