use common::auth::permission::PermissionType;
use dioxus::prelude::*;

use crate::api::protected::signout::post_signout;
use crate::uicomponents::{hooks::{uselocalstorageloginsession::use_local_storage_login_session, usepermissions::use_permissions}, icons::{arrowrightonrectangle::ArrowRightOnRectangle, key::Key, users::Users as UsersIcon}, router::Router};

/// Shared navbar component.
#[component]
pub fn Navbar() -> Element {
    let navigator = use_navigator();
    let mut login_session = use_local_storage_login_session();
    let permissions = use_permissions();

    let can_manage_users = use_memo(move || match &*permissions.read() {
        Some(permissions) => permissions.contains(&PermissionType::UserList),
        None => false,
    });

    let can_manage_permissions = use_memo(move || match &*permissions.read() {
        Some(permissions) => permissions.contains(&PermissionType::PermissionList),
        None => false,
    });

    let signed_in_as = use_memo(move || login_session.get().map(|login_session| login_session.user.email));

    let onsignout = move |_| async move {
        if let Err(err) = post_signout().await {
            warn!("Could not end the session on the server: {err}");
        }

        login_session.set(None);
        navigator.replace(Router::Signin {});
    };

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
            if *can_manage_permissions.read() {
                Link {
                    class: "btn btn-ghost",
                    to: Router::Permissions {},
                    Key {
                        class: "h-[1.25em]",
                    }
                    "Permissions"
                }
            }
            if let Some(email) = &*signed_in_as.read() {
                div {
                    class: "ml-auto flex items-center gap-2",
                    span {
                        class: "hidden sm:inline text-sm opacity-70",
                        "{email}"
                    }
                    button {
                        class: "btn btn-ghost",
                        r#type: "button",
                        onclick: onsignout,
                        ArrowRightOnRectangle {
                            class: "h-[1.25em]",
                        }
                        "Sign out"
                    }
                }
            }
        }

        Outlet::<Router> {}
    }
}
