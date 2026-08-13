use common::auth::{permission::PermissionType, rolewithpermissions::RoleWithPermissions};
use dioxus::prelude::*;
use enum_iterator::all;

use crate::{api::protected::permissions::{get_role_permissions, post_set_role_permissions}, uicomponents::{hooks::usepermissions::use_permissions, permissionrow::PermissionRow}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Saved,
    Failed(String),
}

#[component]
pub fn Permissions() -> Element {
    let permissions = use_permissions();

    let mut component_state = use_signal(|| ComponentState::None);
    let mut draft = use_signal(Vec::<RoleWithPermissions>::new);

    let mut roles = use_resource(move || async move {
        get_role_permissions().await
    });

    let can_edit = use_memo(move || match &*permissions.read() {
        Some(permissions) => permissions.contains(&PermissionType::PermissionEdit),
        None => false,
    });

    let saved = use_memo(move || match &*roles.read() {
        Some(Ok(roles)) => roles.clone(),
        _ => Vec::new(),
    });

    use_effect(move || {
        let Some(Ok(roles)) = &*roles.read() else { return; };
        draft.set(roles.clone());
    });

    let changed = use_memo(move || *draft.read() != *saved.read());
    let working = use_memo(move || *component_state.read() == ComponentState::Working);
    let loading = use_memo(move || roles.read().is_none());
    let load_error = use_memo(move || match &*roles.read() {
        Some(Err(err)) => Some(err.to_string()),
        _ => None,
    });

    let onsave = move |_| async move {
        let changes = draft.read().iter()
            .filter(|role| !saved.read().contains(role))
            .cloned()
            .collect::<Vec<RoleWithPermissions>>();

        component_state.set(ComponentState::Working);

        for role in changes {
            let name = role.name.clone();

            if let Err(err) = post_set_role_permissions(role).await {
                component_state.set(ComponentState::Failed(err.to_string()));
                roles.restart();
                return;
            }

            info!("Changed what the {name} role can do");
        }

        component_state.set(ComponentState::Saved);
        roles.restart();
    };

    let ondiscard = move |_| {
        component_state.set(ComponentState::None);
        draft.set(saved.read().clone());
    };

    rsx! {
        div {
            class: "bg-base-100 min-w-screen min-h-screen",
            div {
                class: "flex flex-col gap-8 max-w-3xl mx-auto p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "Permissions"
                }

                if let ComponentState::Failed(message) = &*component_state.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{message}" },
                    }
                }
                if let ComponentState::Saved = &*component_state.read() {
                    div {
                        class: "alert alert-success", role: "alert",
                        span { "The roles have been updated" },
                    }
                }
                if let Some(message) = &*load_error.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{message}" },
                    }
                }

                if *loading.read() {
                    div {
                        class: "flex items-center justify-center",
                        span { class: "loading loading-xl loading-spinner text-primary" },
                    }
                } else {
                    div {
                        class: "overflow-x-auto",
                        table {
                            class: "table",
                            thead {
                                tr {
                                    th { "Permission" }
                                    for role in draft.read().iter().cloned() {
                                        th {
                                            key: "{role.name}",
                                            class: "text-center",
                                            "{role.name}"
                                        }
                                    }
                                }
                            }
                            tbody {
                                for permission_type in all::<PermissionType>() {
                                    PermissionRow {
                                        permission_type,
                                        draft,
                                        can_edit: *can_edit.read(),
                                        working: *working.read(),
                                        onedit: move |_| component_state.set(ComponentState::None),
                                    }
                                }
                            }
                        }
                    }

                    if *can_edit.read() {
                        div {
                            class: "flex items-center gap-2",
                            button {
                                class: "btn btn-submit",
                                r#type: "button",
                                disabled: !*changed.read() || *working.read(),
                                onclick: onsave,
                                "Save changes"
                            }
                            button {
                                class: "btn btn-ghost",
                                r#type: "button",
                                disabled: !*changed.read() || *working.read(),
                                onclick: ondiscard,
                                "Discard"
                            }
                            span {
                                class: "text-sm opacity-70",
                                "A role gains or loses these the moment you save. You cannot take away your own permission to manage permissions."
                            }
                        }
                    } else {
                        p {
                            class: "text-sm opacity-70",
                            "You can see what each role is allowed to do, but only a role with \"Edit permissions\" can change it."
                        }
                    }
                }
            }
        }
    }
}
