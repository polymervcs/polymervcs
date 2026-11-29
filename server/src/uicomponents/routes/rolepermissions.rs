use std::collections::HashMap;

use common::auth::{permission::PermissionType, role::{ROLE_ADMIN_ID, RoleId}};
use dioxus::prelude::*;
use enum_iterator::all;

use commonui::components::icons::{pencil::Pencil, plus::Plus, trash::Trash};

use crate::{api::protected::{permissions::{get_permissions_for_all_roles, get_permissions_for_user}, roles::{delete_role, get_all_roles, patch_role_name, patch_role_permissions, put_create_role}}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, resetform::reset_form, rolepermissionrow::RolePermissionRow}};

const ADD_ROLE_FORM_ID: &str = "add-role-form";

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Saved,
    Failed(String),
}

#[derive(Clone, PartialEq)]
struct RoleRow {
    id: RoleId,
    name: String,
}

#[derive(Clone, PartialEq)]
enum RoleModal {
    None,
    Rename(RoleRow),
    Delete(RoleRow),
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
        draft.set(current_role_permissions.iter()
            .filter(|(role_id, _)| saved.read().contains_key(role_id))
            .map(|(role_id, permission_types)| (role_id.clone(), permission_types.clone()))
            .collect());
    });

    let role_names = use_memo(move || {
        let Ok(roles) = &*roles.read() else { return HashMap::new(); };
        roles.into_iter()
            .map(|(role_id, role)| (role_id.clone(), role.name.clone()))
            .collect::<HashMap<RoleId, String>>()
    });

    let role_rows = use_memo(move || {
        let mut rows: Vec<RoleRow> = saved.read().values()
            .map(|role| RoleRow { id: role.id.clone(), name: role.name.clone() })
            .collect();
        rows.sort_by(|a, b| a.name.cmp(&b.name));
        rows
    });

    let changed = use_memo(move || {
        let Ok(current_role_permissions) = &*current_role_permissions.read() else { return false; };
        &*draft.read() != current_role_permissions
    });

    let working = use_memo(move || *component_state.read() == ComponentState::Working);

    let mut new_role = use_signal(|| String::new());
    let new_role_is_valid = use_memo(move || (&*new_role.read()).len() >= 1);

    let mut role_modal = use_signal(|| RoleModal::None);
    let mut rename_name = use_signal(|| String::new());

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
        draft.set(current_role_permissions.iter()
            .filter(|(role_id, _)| saved.read().contains_key(role_id))
            .map(|(role_id, permission_types)| (role_id.clone(), permission_types.clone()))
            .collect());
    };

    let onaddrole = move |e: Event<FormData>| async move {
        e.prevent_default();

        component_state.set(ComponentState::Working);

        match put_create_role(new_role.cloned()).await {
            Ok(role) => {
                info!("Added the {} role", role.name);
                new_role.set(String::new());
                reset_form(ADD_ROLE_FORM_ID);
                component_state.set(ComponentState::Saved);
                roles_resource.restart();
                current_role_permissions_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmrename = move |_| async move {
        let RoleModal::Rename(role) = role_modal.cloned() else { return; };
        let name = rename_name.cloned();

        role_modal.set(RoleModal::None);
        component_state.set(ComponentState::Working);

        match patch_role_name(role.id, name).await {
            Ok(role) => {
                info!("Renamed a role to {}", role.name);
                component_state.set(ComponentState::Saved);
                roles_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmdeleterole = move |_| async move {
        let RoleModal::Delete(role) = role_modal.cloned() else { return; };

        role_modal.set(RoleModal::None);
        component_state.set(ComponentState::Working);

        match delete_role(role.id).await {
            Ok(()) => {
                info!("Deleted the {} role", role.name);
                component_state.set(ComponentState::Saved);
                roles_resource.restart();
                current_role_permissions_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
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
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 max-w-3xl mx-auto p-8",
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

                h1 {
                    class: "text-2xl font-title font-bold",
                    "Roles"
                }
                div {
                    class: "overflow-x-auto",
                    table {
                        class: "table",
                        thead {
                            tr {
                                th { "Role" }
                                th { }
                            }
                        }
                        tbody {
                            for row in &*role_rows.read() {
                                tr {
                                    key: "{row.id}",
                                    td { "{row.name}" }
                                    td {
                                        class: "text-right",
                                        button {
                                            class: "btn btn-ghost btn-sm",
                                            r#type: "button",
                                            title: "Rename role",
                                            "aria-label": "Rename {row.name}",
                                            disabled: !can_role_edit || working || row.id == ROLE_ADMIN_ID,
                                            onclick: {
                                                let row = row.clone();
                                                move |_| {
                                                    rename_name.set(row.name.clone());
                                                    role_modal.set(RoleModal::Rename(row.clone()));
                                                }
                                            },
                                            Pencil { class: "h-[1.25em]" }
                                        }
                                        span {
                                            class: if !can_role_edit || working || row.id == ROLE_ADMIN_ID { "cursor-not-allowed" },
                                            button {
                                                class: "btn btn-ghost btn-sm",
                                                r#type: "button",
                                                title: "Delete role",
                                                "aria-label": "Delete {row.name}",
                                                disabled: !can_role_edit || working || row.id == ROLE_ADMIN_ID,
                                                onclick: {
                                                    let row = row.clone();
                                                    move |_| role_modal.set(RoleModal::Delete(row.clone()))
                                                },
                                                Trash { class: "h-[1.25em]" }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
                if can_role_edit {
                    div {
                        class: "card bg-base-200",
                        div {
                            class: "card-body",
                            h2 {
                                class: "card-title text-lg",
                                "Add a role"
                            }
                            form {
                                id: ADD_ROLE_FORM_ID,
                                class: "flex flex-col gap-4",
                                onsubmit: onaddrole,
                                fieldset {
                                    class: "fieldset",
                                    label {
                                        class: "input validator w-full",
                                        Plus {
                                            class: "h-[1em] opacity-50",
                                        }
                                        input {
                                            class: "w-full",
                                            r#type: "text",
                                            name: "name",
                                            placeholder: "Role name",
                                            required: true,
                                            value: "{new_role.read()}",
                                            oninput: move |e| {
                                                e.prevent_default();
                                                new_role.set(e.value());
                                            },
                                        }
                                    }
                                    div {
                                        class: "validator-hint hidden",
                                        "Enter a role name",
                                    }
                                }
                                button {
                                    class: "btn btn-submit self-start",
                                    r#type: "submit",
                                    disabled: !(&*new_role_is_valid.read()) || working,
                                    "Add role"
                                }
                            }
                        }
                    }
                }

                h1 {
                    class: "text-2xl font-title font-bold",
                    "Permissions"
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
                            disabled: !changed || working,
                            onclick: onsave,
                            "Save changes"
                        }
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            disabled: !changed || working,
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

        if let RoleModal::Rename(role) = &*role_modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Rename \"{role.name}\""
                    }
                    fieldset {
                        class: "fieldset py-4",
                        label {
                            class: "input w-full",
                            input {
                                class: "w-full",
                                r#type: "text",
                                value: "{rename_name.read()}",
                                oninput: move |e| rename_name.set(e.value()),
                            }
                        }
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| role_modal.set(RoleModal::None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-submit",
                            r#type: "button",
                            disabled: rename_name.read().trim().is_empty(),
                            onclick: onconfirmrename,
                            "Save"
                        }
                    }
                }
            }
        } else if let RoleModal::Delete(role) = &*role_modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Delete role"
                    }
                    p {
                        class: "py-4",
                        "\"{role.name}\" will be permanently removed. This cannot be undone."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| role_modal.set(RoleModal::None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-error",
                            r#type: "button",
                            onclick: onconfirmdeleterole,
                            "Delete"
                        }
                    }
                }
            }
        }
    }
}
