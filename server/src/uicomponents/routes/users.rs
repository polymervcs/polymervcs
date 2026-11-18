use common::{auth::{INVITE_TOKEN_TTL, invite::{Invite, InviteDelivery}, permission::PermissionType, role::{ROLE_DEVELOPER_ID, Role}, validation::email::Email}, db::user::UserId};
use dioxus::prelude::*;

use commonui::components::{email::{use_email_signal, use_email_validation}, icons::{arrowpath::ArrowPath, link::Link, mail::Mail, trash::Trash}};

use crate::{api::protected::{invite::post_resend_invite, permissions::get_permissions_for_all_users, roles::{get_all_roles, get_roles_for_all_users}, users::{delete_user, get_all_users, put_create_user}}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, resetform::reset_form}};

const INVITE_FORM_ID: &str = "invite-form";

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Invited(Invite),
    Failed(String),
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

    rsx! {
        div {
            class: "bg-base-100 w-full",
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
                if let ComponentState::Invited(invite) = &*component_state.read() {
                    if invite.delivery.unsent_link().is_none() {
                        div {
                            class: "alert alert-success", role: "alert",
                            span { "An invite is on its way to {invite.user.email}" },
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
                                        td { "{row.role.name}" }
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
                                            if let InviteDelivery::NoMailer { .. } = invite.delivery {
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
