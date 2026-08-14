use std::collections::HashMap;

use common::auth::{permission::PermissionType, role::RoleId};
use dioxus::prelude::*;
use enum_iterator::all;

use crate::{api::protected::{permissions::{get_permissions_for_all_roles, get_permissions_for_user}, roles::{get_all_roles, patch_role_permissions}}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, rolepermissionrow::RolePermissionRow}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Saved,
    Failed(String),
}

#[component]
pub fn RolePermissions() -> Element {
    let mut component_state = use_signal(|| ComponentState::None);
    let login_session = use_local_storage_login_session();
    let Some(login_session) = login_session.get() else { return rsx! { }};

    let mut roles_resource = use_resource(move || async move {
        dioxus::Ok(get_all_roles().await?)
    });
    let mut current_role_permissions_resource = use_resource(move || async move {
        dioxus::Ok(get_permissions_for_all_roles().await?)
    });
    let mut can_role_edit_resource = use_resource(move || async move {
        let user_permissions = get_permissions_for_user(login_session.user.id).await?;
        dioxus::Ok(user_permissions.contains(&PermissionType::RoleEdit))
    });
    
    let roles = roles_resource.suspend()?;
    let current_role_permissions = current_role_permissions_resource.suspend()?;
    let can_role_edit = can_role_edit_resource.suspend()?;

    let saved = use_memo(move || match &*roles.read() {
        Ok(roles) => roles.clone(),
        Err(_) => HashMap::new(),
    });

    let mut draft = use_signal(|| HashMap::new());
    use_effect(move || {
        let Ok(current_role_permissions) = &*current_role_permissions.read() else { return; };
        draft.set(current_role_permissions.clone());
    });

    let role_names = use_memo(move || {
        let Ok(roles) = &*roles.read() else { return HashMap::new(); };
        roles.into_iter()
            .map(|(role_id, role)| (role_id.clone(), role.name.clone()))
            .collect::<HashMap<RoleId, String>>()
    });

    let changed = use_memo(move || {
        let Ok(current_role_permissions) = &*current_role_permissions.read() else { return false; };
        &*draft.read() != current_role_permissions
    });

    let working = use_memo(move || *component_state.read() == ComponentState::Working);
    
    let onsave = move |_| async move {
        let changes = &*draft.read();
        component_state.set(ComponentState::Working);

        for (role_id, permission_types) in changes {
            if let Err(err) =  patch_role_permissions(role_id.clone(), permission_types.clone()).await {
                component_state.set(ComponentState::Failed(err.to_string()));
                roles_resource.restart();
                current_role_permissions_resource.restart();
                can_role_edit_resource.restart();
                return;
            }

            let Ok(roles) = &*roles.read() else { return; };
            let Some(role) = roles.get(role_id) else { return; };
            info!("Changed what the {} role can do", role.name);
        }

        component_state.set(ComponentState::Saved);
        roles_resource.restart();
    };

    let ondiscard = move |_| {
        component_state.set(ComponentState::None);
        let Ok(current_role_permissions) = &*current_role_permissions.read() else { return; };
        draft.set(current_role_permissions.clone());
    };

    let load_error = use_memo(move || {
        match (roles.read().as_ref(), current_role_permissions.read().as_ref(), can_role_edit.read().as_ref()) {
            (Err(err), _, _,) |
            (_, Err(err), _,) |
            (_, _, Err(err),) => Some(err.clone()),
            (_, _, _) => None,
        }
    });

    let can_role_edit = *can_role_edit.read().as_ref().unwrap_or(&false);
    let working = *working.read();
    let changed = *changed.read();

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
                if let Some(err) = &*load_error.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{err}" },
                    }
                }
                div {
                    class: "overflow-x-auto",
                    table {
                        class: "table",
                        thead {
                            tr {
                                th { "Permission" }
                                for (role_id, _) in &*draft.read() {
                                    th {
                                        key: "{role_id}",
                                        class: "text-center",
                                        "{role_names.read().get(role_id).unwrap()}"
                                    }
                                }
                            }
                        }
                        tbody {
                            for permission_type in all::<PermissionType>() {
                                RolePermissionRow {
                                    permission_type,
                                    draft,
                                    can_role_edit,
                                    working,
                                    onedit: move |_| component_state.set(ComponentState::None),
                                }
                            }
                        }
                    }
                }
                if can_role_edit {
                    div {
                        class: "flex items-center gap-2",
                        button {
                            class: "btn btn-submit",
                            r#type: "button",
                            disabled: changed || working,
                            onclick: onsave,
                            "Save changes"
                        }
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            disabled: changed || working,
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
