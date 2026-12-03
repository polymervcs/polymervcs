use std::collections::HashMap;

use common::{auth::{INVITE_TOKEN_TTL, PASSWORD_RESET_TOKEN_TTL, invite::Invite, linkdelivery::LinkDelivery, permission::PermissionType, role::{ROLE_DEVELOPER_ID, Role, RoleId}, validation::email::Email}, db::user::UserId};
use dioxus::prelude::*;

use commonui::components::{email::{use_email_signal, use_email_validation}, icons::{arrowpath::ArrowPath, key::Key, link::Link, mail::Mail, trash::Trash}};

use crate::{api::protected::{invite::post_resend_invite, passwordreset::{post_force_password_reset, post_send_password_reset}, permissions::get_permissions_for_all_users, roles::{get_all_roles, get_roles_for_all_users}, users::{delete_user, get_all_users, patch_user_role, put_create_user}}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, resetform::reset_form}};

const INVITE_FORM_ID: &str = "invite-form";

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Invited(Invite),
    ResetSent(ResetSent),
    Failed(String),
}

#[derive(Debug, PartialEq)]
struct ResetSent {
    email: String,
    delivery: LinkDelivery,
    // A forced reset locks the user out and reuses the invite flow
    forced: bool,
}

/// A user as it is shown in the table, so the markup stays free of formatting.
#[derive(Clone, PartialEq)]
struct UserRow {
    id: UserId,
    email: String,
    role: Role,
    created_at: String,
    confirmed: bool,
    is_self: bool,
}

#[component]
pub fn Users() -> Element {
    let login_session = use_local_storage_login_session();
    let Some(login_session) = login_session.get() else { return rsx! { }};

    let mut component_state = use_signal(|| ComponentState::None);    
    let mut pending_delete = use_signal(|| Option::<UserRow>::None);
    let mut pending_reset = use_signal(|| Option::<UserRow>::None);
    // Roles picked but not yet saved, so a failed change snaps back to the saved role
    let mut role_drafts = use_signal(HashMap::<UserId, RoleId>::new);

    let mut all_users = use_resource(move || async move {
        get_all_users().await
    });
    let all_roles = use_resource(move || async move {
        get_all_roles().await
    });
    let mut all_user_roles = use_resource(move || async move {
        get_roles_for_all_users().await
    });
    let all_user_permissions = use_resource(move || async move {
        get_permissions_for_all_users().await
    });
    let current_user_permissions = use_memo(move || {
        let Some(Ok(all_user_permissions)) = &*all_user_permissions.read() else { return vec![]; };
        all_user_permissions.get(&login_session.user.id).unwrap_or(&vec![]).clone()
    });

    let loading = use_memo(move || {
        all_users.read().is_none() ||
        all_roles.read().is_none() ||
        all_user_roles.read().is_none() ||
        all_user_permissions.read().is_none()
    });
    let load_error = use_memo(move || {
        match (&*all_users.read(), &*all_roles.read(), &*all_user_roles.read(), &*all_user_permissions.read()) {
            (Some(Err(err)), _, _, _) |
            (_, Some(Err(err)), _, _) |
            (_, _, Some(Err(err)), _) |
            (_, _, _, Some(Err(err))) => Some(err.to_string()),
            (_, _, _, _) => None,
        }
    });

    let can_add = use_memo(move || (&*current_user_permissions.read()).contains(&PermissionType::UserCreate));
    let can_remove = use_memo(move || (&*current_user_permissions.read()).contains(&PermissionType::UserDelete));
    let can_reset = use_memo(move || (&*current_user_permissions.read()).contains(&PermissionType::UserResetPassword));
    let can_edit_role = use_memo(move || (&*current_user_permissions.read()).contains(&PermissionType::UserEditRole));

    let sorted_roles = use_memo(move || {
        let Some(Ok(roles)) = &*all_roles.read() else { return vec![]; };
        let mut roles: Vec<Role> = roles.values().cloned().collect();
        roles.sort_by(|a, b| a.name.cmp(&b.name));
        roles
    });

    let rows = use_memo(move || {
        let Some(Ok(users)) = &*all_users.read() else { return vec![]; };
        let Some(Ok(user_roles)) = &*all_user_roles.read() else { return vec![]; };

        // all_users and all_user_roles reload separately, so a just-invited user can briefly have no role yet
        users.iter().filter_map(|user| Some(UserRow {
            id: user.id,
            email: user.email.clone(),
            role: user_roles.get(&user.id)?.clone(),
            created_at: user.created_at.strftime("%Y-%m-%d").to_string(),
            confirmed: user.confirmed_at.is_some(),
            is_self: &login_session.user.id == &user.id,
        })).collect()
    });

    let mut email = use_email_signal();
    let email_validation = use_email_validation(email);
    
    let mut role_id = use_signal(|| ROLE_DEVELOPER_ID);
    let invite_ttl_days = INVITE_TOKEN_TTL.as_secs() / (60 * 60 * 24);
    let password_reset_ttl_hours = PASSWORD_RESET_TOKEN_TTL.as_secs() / (60 * 60);
    

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        if (&*email_validation.read()).is_err() { return; };

        component_state.set(ComponentState::Working);

        match put_create_user(email.cloned().email, role_id.cloned()).await {
            Ok(invite) => {
                info!("Invited {}", &invite.user.email);
                email.set(Email{ email: String::new() });
                role_id.set(ROLE_DEVELOPER_ID);
                reset_form(INVITE_FORM_ID);
                component_state.set(ComponentState::Invited(invite));
                all_users.restart();
                all_user_roles.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmdelete = move |_| async move {
        let Some(user) = pending_delete.cloned() else { return; };

        pending_delete.set(None);
        component_state.set(ComponentState::Working);

        match delete_user(user.id).await {
            Ok(()) => {
                info!("Removed user {}", user.email);
                component_state.set(ComponentState::None);
                all_users.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onchangerole = move |user: UserRow, role_id: String| async move {
        let Some(role) = sorted_roles.read().iter().find(|role| role.id.to_string() == role_id).cloned() else { return; };

        role_drafts.write().insert(user.id, role.id.clone());
        component_state.set(ComponentState::Working);

        match patch_user_role(user.id, role.id).await {
            Ok(role) => {
                info!("Moved {} to the {} role", user.email, role.name);
                component_state.set(ComponentState::None);
                all_user_roles.restart();
            },
            Err(err) => {
                role_drafts.write().remove(&user.id);
                component_state.set(ComponentState::Failed(err.to_string()));
            },
        }
    };

    // Drop drafts once the reloaded roles have caught up with them
    use_effect(move || {
        let Some(Ok(user_roles)) = &*all_user_roles.read() else { return; };
        role_drafts.write().retain(|user_id, role_id| user_roles.get(user_id).map(|role| &role.id) != Some(role_id));
    });

    let mut onconfirmreset = move |forced: bool| async move {
        let Some(user) = pending_reset.cloned() else { return; };

        pending_reset.set(None);
        component_state.set(ComponentState::Working);

        let result = match forced {
            false => post_send_password_reset(user.id).await
                .map(|reset| ResetSent { email: reset.user.email, delivery: reset.delivery, forced }),
            true => post_force_password_reset(user.id).await
                .map(|invite| ResetSent { email: invite.user.email, delivery: invite.delivery, forced }),
        };

        match result {
            Ok(sent) => {
                info!("Started a {} password reset for {}", if forced { "forced" } else { "" }, user.email);
                component_state.set(ComponentState::ResetSent(sent));
                if forced {
                    all_users.restart();
                }
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 p-8",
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
                if let ComponentState::Invited(invite) = &*component_state.read() {
                    if invite.delivery.unsent_link().is_none() {
                        div {
                            class: "alert alert-success", role: "alert",
                            span { "An invite is on its way to {invite.user.email}" },
                        }
                    }
                }
                if let ComponentState::ResetSent(reset) = &*component_state.read() {
                    if reset.forced {
                        div {
                            class: "alert alert-info", role: "alert",
                            span { "{reset.email} has been signed out everywhere, and can't use the server until they choose a new password." },
                        }
                    }
                    if let Some(link) = reset.delivery.unsent_link() {
                        div {
                            class: "alert alert-warning flex flex-col items-stretch gap-3", role: "alert",
                            span {
                                if let LinkDelivery::NoMailer { .. } = reset.delivery {
                                    "Email is not set up on this server, so no password reset was sent to {reset.email}. "
                                } else {
                                    "The password reset email to {reset.email} could not be sent. "
                                }
                                if reset.forced {
                                    "Share this link with them instead. It can be used once, and expires in {invite_ttl_days} days."
                                } else {
                                    "Share this link with them instead. It can be used once, and expires in {password_reset_ttl_hours} hours."
                                }
                            }
                            label {
                                class: "input w-full text-base-content",
                                Link { class: "h-[1em] opacity-50" }
                                input {
                                    class: "w-full",
                                    r#type: "text",
                                    readonly: true,
                                    "aria-label": "Password reset link for {reset.email}",
                                    value: "{link}",
                                }
                            }
                        }
                    } else {
                        div {
                            class: "alert alert-success", role: "alert",
                            span { "A password reset link is on its way to {reset.email}" },
                        }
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
                                for row in &*rows.read() {
                                     tr {
                                        key: "{row.id}",
                                        td { "{row.email}" }
                                        td {
                                            if *can_edit_role.read() && !row.is_self {
                                                select {
                                                    class: "select select-sm w-auto",
                                                    "aria-label": "Role for {row.email}",
                                                    disabled: *component_state.read() == ComponentState::Working,
                                                    onchange: {
                                                        let row = row.clone();
                                                        move |e: Event<FormData>| onchangerole(row.clone(), e.value())
                                                    },
                                                    for role in &*sorted_roles.read() {
                                                        option {
                                                            key: "{role.id}",
                                                            value: "{role.id}",
                                                            selected: role_drafts.read().get(&row.id).unwrap_or(&row.role.id) == &role.id,
                                                            "{role.name}"
                                                        }
                                                    }
                                                }
                                            } else {
                                                "{row.role.name}"
                                            }
                                        }
                                        td { "{row.created_at}" }
                                        td {
                                            if row.confirmed {
                                                span { class: "badge badge-success badge-sm", "Active" }
                                            } else {
                                                span { class: "badge badge-warning badge-sm", "Invited" }
                                            }
                                        }
                                        td {
                                            // Keeps the action buttons on one row
                                            class: "text-right whitespace-nowrap",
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
                                                                    Ok(invite) => {
                                                                        info!("Resent the invite for {}", row.email);
                                                                        component_state.set(ComponentState::Invited(invite));
                                                                    },
                                                                    Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
                                                                }
                                                            }
                                                        }
                                                    },
                                                    ArrowPath { class: "h-[1.25em]" }
                                                }
                                            }
                                            if *can_reset.read() && row.confirmed && !row.is_self {
                                                button {
                                                    class: "btn btn-ghost btn-sm",
                                                    r#type: "button",
                                                    title: "Reset password",
                                                    "aria-label": "Reset the password for {row.email}",
                                                    onclick: {
                                                        let row = row.clone();
                                                        move |_| pending_reset.set(Some(row.clone()))
                                                    },
                                                    Key { class: "h-[1.25em]" }
                                                }
                                            }
                                            if *can_remove.read() && !row.is_self {
                                                button {
                                                    class: "btn btn-ghost btn-sm text-error",
                                                    r#type: "button",
                                                    title: "Remove user",
                                                    "aria-label": "Remove {row.email}",
                                                    onclick: {
                                                        let row = row.clone();
                                                        move |_| pending_delete.set(Some(row.clone()))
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
                                id: INVITE_FORM_ID,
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
                                            value: "{email.read().email}",
                                            oninput: move |e| {
                                                e.prevent_default();
                                                email.write().email = e.value();
                                            },
                                        }
                                    }
                                    div {
                                        class: "validator-hint hidden",
                                        "Enter a valid email address",
                                    }
                                }
                                button {
                                    class: "btn btn-submit self-start",
                                    r#type: "submit",
                                    disabled: (&*email_validation.read()).is_err() || *component_state.read() == ComponentState::Working,
                                    "Send invite"
                                }
                            }
                            // Kept outside the form so Enter in the link field can't submit another invite
                            if let ComponentState::Invited(invite) = &*component_state.read() {
                                if let Some(link) = invite.delivery.unsent_link() {
                                    div {
                                        class: "alert alert-warning flex flex-col items-stretch gap-3 mt-2", role: "alert",
                                        span {
                                            if let LinkDelivery::NoMailer { .. } = invite.delivery {
                                                "Email is not set up on this server, so no invite was sent to {invite.user.email}. "
                                            } else {
                                                "The invite email to {invite.user.email} could not be sent. "
                                            }
                                            "Share this link with them instead. It can be used once, and expires in {invite_ttl_days} days."
                                        }
                                        label {
                                            class: "input w-full text-base-content",
                                            Link { class: "h-[1em] opacity-50" }
                                            input {
                                                class: "w-full",
                                                r#type: "text",
                                                readonly: true,
                                                "aria-label": "Invite link for {invite.user.email}",
                                                value: "{link}",
                                            }
                                        }
                                    }
                                }
                            }
                        }
                    }
                }
            }
        }

        if let Some(user) = &*pending_reset.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Reset password"
                    }
                    p {
                        class: "pt-4",
                        "Send reset link: {user.email} gets a single use link to choose a new password. Their current password keeps working until they do, and choosing one signs them out everywhere."
                    }
                    p {
                        class: "py-4",
                        "Force reset: {user.email} is signed out everywhere right away, their current password stops working, and they can't use the server until they choose a new one from the link they're sent."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| pending_reset.set(None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-error",
                            r#type: "button",
                            onclick: move |_| onconfirmreset(true),
                            "Force reset"
                        }
                        button {
                            class: "btn btn-primary",
                            r#type: "button",
                            onclick: move |_| onconfirmreset(false),
                            "Send reset link"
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
