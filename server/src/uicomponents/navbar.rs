use common::auth::permission::PermissionType;
use dioxus::prelude::*;

use crate::uicomponents::{hooks::usepermissions::use_permissions, icons::users::Users as UsersIcon, router::Router};

/// Shared navbar component.
#[component]
pub fn Navbar() -> Element {
    let permissions = use_permissions();

    let can_manage_users = use_memo(move || match &*permissions.read() {
        Some(permissions) => permissions.contains(&PermissionType::UserList),
        None => false,
    });

    rsx! {
        div {
            id: "navbar",
            class: "navbar bg-base-200 gap-2",
            Link {
                class: "btn btn-ghost",
                to: Router::Home {},
                "Home"
            }
            if *can_manage_users.read() {
                Link {
                    class: "btn btn-ghost",
                    to: Router::Users {},
                    UsersIcon {
                        class: "h-[1.25em]",
                    }
                    "Users"
                }
            }
        }

        Outlet::<Router> {}
    }
}
