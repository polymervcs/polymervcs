use std::collections::HashSet;

use common::auth::permission::PermissionType;
use dioxus::prelude::*;

use crate::api::protected::permissions::get_permissions_for_user;
use crate::api::protected::signout::post_signout;
use crate::api::protected::update::get_update;
use commonui::components::icons::{arrowrightonrectangle::ArrowRightOnRectangle, key::Key, link::Link as LinkIcon, lockclosed::LockClosed, users::Users as UsersIcon};

use crate::uicomponents::{hooks::{uselocalstorageloginsession::use_local_storage_login_session}, router::Router};

const VERSION: &str = env!("CARGO_PKG_VERSION");

/// Shared navbar component.
#[component]
pub fn Navbar() -> Element {
    let navigator = use_navigator();
    let mut login_session = use_local_storage_login_session();

    let current_user_permissions_resource = use_resource(move || async move {
        dioxus::Ok(match login_session.get() {
            Some(login_session) => get_permissions_for_user(login_session.user.id).await?,
            None => HashSet::new(),
        })        
    });

    let can_manage_users = use_memo(move || match &*current_user_permissions_resource.read() {
        Some(Ok(permissions)) => permissions.contains(&PermissionType::UserList),
        _ => false,
    });

    let can_view_role_permissions = use_memo(move || match &*current_user_permissions_resource.read() {
        Some(Ok(permissions)) => permissions.contains(&PermissionType::RoleList),
        _ => false,
    });

    let can_view_lock_rules = use_memo(move || match &*current_user_permissions_resource.read() {
        Some(Ok(permissions)) => permissions.contains(&PermissionType::LockRuleList),
        _ => false,
    });

    let can_view_locks = use_memo(move || match &*current_user_permissions_resource.read() {
        Some(Ok(permissions)) => permissions.contains(&PermissionType::LockList),
        _ => false,
    });

    let can_view_webhooks = use_memo(move || match &*current_user_permissions_resource.read() {
        Some(Ok(permissions)) => permissions.contains(&PermissionType::WebhookList),
        _ => false,
    });

    let signed_in_as =use_memo(move || login_session.get().map(|login_session| login_session.user.email));

    // Only a newer version is ever shown; failed checks are treated as nothing to show
    let available_update = use_resource(move || async move {
        let signed_in = signed_in_as.read().is_some();
        match signed_in {
            true => get_update().await.ok().flatten(),
            false => None,
        }
    });

    let onsignout = move |_| async move {
        if let Err(err) = post_signout().await {
            warn!("Could not end the session on the server: {err}");
        }

        login_session.set(None);
        navigator.replace(Router::Signin {});
    };

    rsx! {
        div {
            class: "min-h-screen flex flex-col",
            div {
                id: "navbar",
                class: "navbar bg-base-200 gap-2 flex-wrap",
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
                if *can_view_role_permissions.read() {
                    Link {
                        class: "btn btn-ghost",
                        to: Router::RolePermissions {},
                        Key {
                            class: "h-[1.25em]",
                        }
                        "Roles & Permissions"
                    }
                }
                if *can_view_lock_rules.read() {
                    Link {
                        class: "btn btn-ghost",
                        to: Router::LockRules {},
                        LockClosed {
                            class: "h-[1.25em]",
                        }
                        "Lock Rules"
                    }
                }
                if *can_view_locks.read() {
                    Link {
                        class: "btn btn-ghost",
                        to: Router::Locks {},
                        LockClosed {
                            class: "h-[1.25em]",
                        }
                        "File Locks"
                    }
                }
                if *can_view_webhooks.read() {
                    Link {
                        class: "btn btn-ghost",
                        to: Router::Webhooks {},
                        LinkIcon {
                            class: "h-[1.25em]",
                        }
                        "Webhooks"
                    }
                }
                if let Some(email) = &*signed_in_as.read() {
                    div {
                        class: "ml-auto flex items-center gap-2",
                        Link {
                            class: "btn btn-ghost",
                            to: Router::User {},
                            "{email}"
                        }
                        span {
                            class: "hidden sm:inline text-sm opacity-70",
                            "v{VERSION}"
                        }
                        if let Some(Some(latest)) = &*available_update.read() {
                            span {
                                class: "hidden sm:inline text-sm text-success",
                                "v{latest} is available"
                            }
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
            div {
                class: "flex-1 flex flex-col",
                SuspenseBoundary {
                    fallback: |_| rsx! {
                        div {
                            class: "flex items-center justify-center",
                            span { class: "loading loading-xl loading-spinner text-primary" },
                        }
                    },
                    Outlet::<Router> {}
                }
            }
        }
    }
}
