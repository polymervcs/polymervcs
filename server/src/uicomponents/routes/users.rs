use common::{auth::{newuser::NewUser, permission::PermissionType, role::ROLE_DEVELOPER_NAME}, db::user::UserId};
use dioxus::prelude::*;
use validator::Validate;

use crate::{api::protected::users::{post_create_user, post_delete_user, post_resend_invite, get_role_names, get_users}, uicomponents::{hooks::{uselocalstorageloginsession::use_local_storage_login_session, usepermissions::use_permissions}, icons::{arrowpath::ArrowPath, mail::Mail, trash::Trash}}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Invited(String),
    Failed(String),
}

/// A user as it is shown in the table, so the markup stays free of formatting.
#[derive(Clone, PartialEq)]
struct UserRow {
    id: UserId,
    email: String,
    roles: String,
    created_at: String,
    confirmed: bool,
    is_self: bool,
}

#[component]
pub fn Users() -> Element {
    let login_session = use_local_storage_login_session();
    let permissions = use_permissions();

    let mut component_state = use_signal(|| ComponentState::None);
    let mut new_user = use_signal(new_developer);
    let mut pending_delete = use_signal(|| Option::<UserRow>::None);

    // The access token rides along in the Authorization header, but these still
    // wait for a session so they do not fire while signed out - and so they run
    // again once one arrives.
    let mut users = use_resource(move || async move {
        if login_session.get().is_none() { return Ok(Vec::new()); };

        get_users().await
    });

    let role_names = use_resource(move || async move {
        if login_session.get().is_none() { return Vec::new(); };

        get_role_names().await.unwrap_or_default()
    });

    let can_add = use_memo(move || has_permission(permissions, PermissionType::UserCreate));
    let can_remove = use_memo(move || has_permission(permissions, PermissionType::UserDelete));

    let rows = use_memo(move || {
        let signed_in_as = login_session.get().map(|login_session| login_session.user.id);

        let Some(Ok(users)) = &*users.read() else { return Vec::new(); };

        users.iter().map(|user_with_roles| UserRow {
            id: user_with_roles.user.id,
            email: user_with_roles.user.email.clone(),
            roles: user_with_roles.roles.join(", "),
            created_at: user_with_roles.user.created_at.strftime("%Y-%m-%d").to_string(),
            confirmed: user_with_roles.user.confirmed_at.is_some(),
            is_self: signed_in_as == Some(user_with_roles.user.id),
        }).collect()
    });
    let loading = use_memo(move || users.read().is_none());
    let load_error = use_memo(move || match &*users.read() {
        Some(Err(err)) => Some(err.to_string()),
        _ => None,
    });

    let validation = use_memo(move || (&*new_user.read()).validate());

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        let Ok(_) = &*validation.read() else { return; };

        component_state.set(ComponentState::Working);

        match post_create_user(new_user.cloned()).await {
            Ok(user_with_roles) => {
                info!("Invited {}", user_with_roles.user.email);
                new_user.set(new_developer());
                component_state.set(ComponentState::Invited(user_with_roles.user.email));
                users.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmdelete = move |_| async move {
        let Some(user) = pending_delete.cloned() else { return; };

        pending_delete.set(None);
        component_state.set(ComponentState::Working);

        match post_delete_user(user.id).await {
            Ok(()) => {
                info!("Removed user {}", user.email);
                component_state.set(ComponentState::None);
                users.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    rsx! {
        div {
            class: "bg-base-100 min-w-screen min-h-screen",
            div {
                class: "flex flex-col gap-8 max-w-3xl mx-auto p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "Users"
                }

                if let ComponentState::Failed(message) = &*component_state.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{message}" },
                    }
                }
                if let ComponentState::Invited(email) = &*component_state.read() {
                    div {
                        class: "alert alert-success", role: "alert",
                        span { "An invite is on its way to {email}" },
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
                                    th { "Email" }
                                    th { "Roles" }
                                    th { "Added" }
                                    th { "Status" }
                                    th { }
                                }
                            }
                            tbody {
                                for row in rows.read().iter().cloned() {
                                    tr {
                                        key: "{row.id}",
                                        td { "{row.email}" }
                                        td { "{row.roles}" }
                                        td { "{row.created_at}" }
                                        td {
                                            if row.confirmed {
                                                span { class: "badge badge-success badge-sm", "Active" }
                                            } else {
                                                span { class: "badge badge-warning badge-sm", "Invited" }
                                            }
                                        }
                                        td {
                                            class: "text-right",
                                            if *can_add.read() && !row.confirmed {
                                                button {
                                                    class: "btn btn-ghost btn-sm",
                                                    r#type: "button",
                                                    title: "Resend invite",
                                                    "aria-label": "Resend the invite for {row.email}",
                                                    onclick: {
                                                        let row = row.clone();
                                                        move |_| {
                                                            let row = row.clone();
                                                            async move {
                                                                component_state.set(ComponentState::Working);

                                                                match post_resend_invite(row.id).await {
                                                                    Ok(()) => {
                                                                        info!("Resent the invite for {}", row.email);
                                                                        component_state.set(ComponentState::Invited(row.email));
                                                                    },
                                                                    Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
                                                                }
                                                            }
                                                        }
                                                    },
                                                    ArrowPath { class: "h-[1.25em]" }
                                                }
                                            }
                                            if *can_remove.read() && !row.is_self {
                                                button {
                                                    class: "btn btn-ghost btn-sm text-error",
                                                    r#type: "button",
                                                    title: "Remove user",
                                                    "aria-label": "Remove {row.email}",
                                                    onclick: move |_| pending_delete.set(Some(row.clone())),
                                                    Trash { class: "h-[1.25em]" }
                                                }
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                if *can_add.read() {
                    div {
                        class: "card bg-base-200",
                        div {
                            class: "card-body",
                            h2 {
                                class: "card-title text-lg",
                                "Invite a user"
                            }
                            p {
                                class: "text-sm opacity-70",
                                "They are emailed a single use link to choose their own password."
                            }
                            form {
                                class: "flex flex-col gap-4",
                                onsubmit: onsubmit,
                                fieldset {
                                    class: "fieldset",
                                    label {
                                        class: "input validator w-full",
                                        Mail {
                                            class: "h-[1em] opacity-50",
                                        }
                                        input {
                                            class: "w-full",
                                            r#type: "email",
                                            name: "email",
                                            placeholder: "Email",
                                            required: true,
                                            value: "{new_user.read().email}",
                                            oninput: move |e| {
                                                e.prevent_default();
                                                new_user.write().email = e.value();
                                            },
                                        }
                                    }
                                    div {
                                        class: "validator-hint hidden",
                                        "Enter a valid email address",
                                    }
                                }
                                select {
                                    class: "select w-full",
                                    name: "role",
                                    "aria-label": "Role",
                                    value: "{new_user.read().role_name}",
                                    onchange: move |e| {
                                        new_user.write().role_name = e.value();
                                    },
                                    for role_name in role_names.read().clone().unwrap_or_default() {
                                        option {
                                            key: "{role_name}",
                                            value: "{role_name}",
                                            // The options arrive after the select does, and the
                                            // browser defaults to the first one, so each option
                                            // has to say whether it is the chosen role.
                                            selected: role_name == new_user.read().role_name,
                                            "{role_name}"
                                        }
                                    }
                                }
                                button {
                                    class: "btn btn-submit self-start",
                                    r#type: "submit",
                                    disabled: (&*validation.read()).is_err() || *component_state.read() == ComponentState::Working,
                                    "Send invite"
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(user) = &*pending_delete.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Remove user"
                    }
                    p {
                        class: "py-4",
                        "{user.email} will lose access to this server immediately. This cannot be undone."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| pending_delete.set(None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-error",
                            r#type: "button",
                            onclick: onconfirmdelete,
                            "Remove"
                        }
                    }
                }
            }
        }
    }
}

fn new_developer() -> NewUser {
    NewUser {
        email: String::new(),
        role_name: ROLE_DEVELOPER_NAME.to_string(),
    }
}

fn has_permission(permissions: Resource<Vec<PermissionType>>, permission_type: PermissionType) -> bool {
    match &*permissions.read() {
        Some(permissions) => permissions.contains(&permission_type),
        None => false,
    }
}

