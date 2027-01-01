use std::{collections::HashMap, time::Duration};

use common::{auth::{createdservicetoken::CreatedServiceToken, role::{Role, RoleId}, servicetoken::{ServiceToken, ServiceTokenId}, serviceuser::ServiceUser, validation::servicename::ServiceName}, db::user::UserId};
use dioxus::prelude::*;
use jiff::Timestamp;

use commonui::components::icons::{key::Key, trash::Trash};

use crate::{api::protected::{roles::get_all_roles, servicetokens::{delete_service_token, get_all_service_tokens, post_service_token}, serviceusers::{delete_service_user, get_all_service_users, patch_service_user_role, post_service_user}}, uicomponents::hooks::uselocalstorageloginsession::use_local_storage_login_session};

const EXPIRIES: [(&str, Option<u64>); 4] = [("30 days", Some(30)), ("90 days", Some(90)), ("1 year", Some(365)), ("Never", None)];
const DEFAULT_EXPIRY: &str = "90 days";

#[derive(Debug)]
enum ComponentState {
    None,
    Working,
    TokenCreated(CreatedServiceToken),
    Done(String),
    Failed(String),
}

#[derive(Clone, PartialEq)]
enum ServiceUserModal {
    None,
    Delete(ServiceUser),
    Revoke(TokenRow),
}

#[derive(Clone, PartialEq)]
struct TokenRow {
    id: ServiceTokenId,
    name: ServiceName,
    service_user: String,
    created_at: String,
    expires_at: Option<String>,
    expired: bool,
    last_used_at: Option<String>,
}

impl TokenRow {
    fn new(service_token: &ServiceToken, service_user: String) -> Self {
        Self {
            id: service_token.id,
            name: service_token.name.clone(),
            service_user,
            created_at: service_token.created_at.strftime("%Y-%m-%d").to_string(),
            expires_at: service_token.expires_at.map(|at| at.strftime("%Y-%m-%d").to_string()),
            expired: service_token.expires_at.is_some_and(|at| at <= Timestamp::now()),
            last_used_at: service_token.last_used_at.map(|at| at.strftime("%Y-%m-%d %H:%M UTC").to_string()),
        }
    }
}

// An empty field isn't shown as a mistake, as it may just not be filled in yet
fn name_error(name: &str) -> Option<String> {
    match name.is_empty() {
        true => None,
        false => ServiceName::try_new(name).err().map(|err| err.to_string()),
    }
}

// The page is long enough for the outcome of a form to otherwise appear out of sight
async fn scroll_into_view(e: Event<MountedData>) {
    let options = ScrollToOptions { vertical: ScrollLogicalPosition::Center, ..Default::default() };
    if let Err(err) = e.scroll_to_with_options(options).await {
        warn!("Failed to scroll to a message: {err}");
    }
}

#[component]
pub fn ServiceUsers() -> Element {
    let login_session = use_local_storage_login_session();
    if login_session.get().is_none() { return rsx! { }; }

    let mut component_state = use_signal(|| ComponentState::None);
    let mut modal = use_signal(|| ServiceUserModal::None);
    // Roles picked but not yet saved, so a failed change snaps back to the saved role
    let mut role_drafts = use_signal(HashMap::<UserId, RoleId>::new);

    // Not suspended on, as that would scroll back to the top on each reload, away from a token that's shown only once
    let mut service_users = use_resource(move || async move {
        get_all_service_users().await
    });
    let mut service_tokens = use_resource(move || async move {
        get_all_service_tokens().await
    });
    let roles = use_resource(move || async move {
        get_all_roles().await
    });

    let loading = use_memo(move || {
        service_users.read().is_none() ||
        service_tokens.read().is_none() ||
        roles.read().is_none()
    });
    let load_error = use_memo(move || {
        match (&*service_users.read(), &*service_tokens.read(), &*roles.read()) {
            (Some(Err(err)), _, _) |
            (_, Some(Err(err)), _) |
            (_, _, Some(Err(err))) => Some(err.to_string()),
            (_, _, _) => None,
        }
    });

    let sorted_roles = use_memo(move || {
        let Some(Ok(roles)) = &*roles.read() else { return vec![]; };
        let mut roles: Vec<Role> = roles.values().cloned().collect();
        roles.sort_by(|a, b| a.name.cmp(&b.name));
        roles
    });

    let service_user_rows = use_memo(move || match &*service_users.read() {
        Some(Ok(service_users)) => service_users.clone(),
        _ => vec![],
    });

    let token_rows = use_memo(move || {
        let Some(Ok(service_tokens)) = &*service_tokens.read() else { return vec![]; };
        // Both reload separately, so a just-deleted service user's tokens can briefly have none
        service_tokens.iter().filter_map(|service_token| {
            let service_user = service_user_rows.read().iter().find(|service_user| service_user.id == service_token.service_user_id)?.name.to_string();
            Some(TokenRow::new(service_token, service_user))
        }).collect::<Vec<_>>()
    });

    let mut new_name = use_signal(String::new);
    let mut new_role_id = use_signal(|| RoleId::DEVELOPER);
    let new_name_error = use_memo(move || name_error(&new_name.read()));

    let mut token_name = use_signal(String::new);
    let mut token_expiry = use_signal(|| DEFAULT_EXPIRY.to_string());
    let mut token_service_user_id = use_signal(|| Option::<UserId>::None);
    let token_name_error = use_memo(move || name_error(&token_name.read()));
    // The one picked, unless it was deleted since
    let token_service_user = use_memo(move || {
        let service_users = service_user_rows.read();
        service_users.iter()
            .find(|service_user| Some(service_user.id) == token_service_user_id())
            .or(service_users.first())
            .cloned()
    });

    // Drop drafts once the reloaded service users have caught up with them
    use_effect(move || {
        let service_users = service_user_rows.read();
        role_drafts.write().retain(|id, role_id| service_users.iter().any(|service_user| service_user.id == *id && service_user.role_id != *role_id));
    });

    let onaddserviceuser = move |e: Event<FormData>| async move {
        e.prevent_default();
        component_state.set(ComponentState::Working);

        match post_service_user(new_name.cloned(), new_role_id()).await {
            Ok(service_user) => {
                info!("Added a service user");
                new_name.set(String::new());
                token_service_user_id.set(Some(service_user.id));
                component_state.set(ComponentState::Done(format!("Added the {} service user. Make a token below to use it.", service_user.name)));
                service_users.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onchangerole = move |service_user: ServiceUser, role_id: String| async move {
        let Some(role) = sorted_roles.read().iter().find(|role| role.id.to_string() == role_id).cloned() else { return; };

        role_drafts.write().insert(service_user.id, role.id);
        component_state.set(ComponentState::Working);

        match patch_service_user_role(service_user.id, role.id).await {
            Ok(service_user) => {
                info!("Changed a service user's role");
                component_state.set(ComponentState::Done(format!("Moved {} to the {} role", service_user.name, role.name)));
                service_users.restart();
            },
            Err(err) => {
                role_drafts.write().remove(&service_user.id);
                component_state.set(ComponentState::Failed(err.to_string()));
            },
        }
    };

    let onmaketoken = move |e: Event<FormData>| async move {
        e.prevent_default();
        let Some(service_user) = token_service_user.cloned() else { return; };
        let expires_at = EXPIRIES.iter()
            .find(|(label, _)| *label == *token_expiry.read())
            .and_then(|(_, days)| *days)
            .map(|days| Timestamp::now() + Duration::from_hours(24 * days));

        component_state.set(ComponentState::Working);

        match post_service_token(service_user.id, token_name.cloned(), expires_at).await {
            Ok(created) => {
                info!("Made a service token");
                token_name.set(String::new());
                component_state.set(ComponentState::TokenCreated(created));
                service_tokens.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmdelete = move |_| async move {
        let ServiceUserModal::Delete(service_user) = modal.cloned() else { return; };

        modal.set(ServiceUserModal::None);
        component_state.set(ComponentState::Working);

        match delete_service_user(service_user.id).await {
            Ok(()) => {
                info!("Deleted a service user");
                component_state.set(ComponentState::Done(format!("Deleted the {} service user and its tokens", service_user.name)));
                service_users.restart();
                service_tokens.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmrevoke = move |_| async move {
        let ServiceUserModal::Revoke(token) = modal.cloned() else { return; };

        modal.set(ServiceUserModal::None);
        component_state.set(ComponentState::Working);

        match delete_service_token(token.id).await {
            Ok(()) => {
                info!("Revoked a service token");
                component_state.set(ComponentState::Done(format!("Revoked the {} token of {}", token.name, token.service_user)));
                service_tokens.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let working = matches!(&*component_state.read(), ComponentState::Working);

    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "Service Users"
                }
                p {
                    class: "text-sm opacity-70",
                    "Service users are for build servers and other programs. They can't sign in, and use the server with a token instead, as far as their role allows."
                }

                if let ComponentState::Failed(message) = &*component_state.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        onmounted: scroll_into_view,
                        span { "{message}" },
                    }
                }
                if let ComponentState::Done(message) = &*component_state.read() {
                    div {
                        class: "alert alert-success", role: "alert",
                        onmounted: scroll_into_view,
                        span { "{message}" },
                    }
                }
                if let Some(err) = &*load_error.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{err}" },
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
                                    th { "Name" }
                                    th { "Role" }
                                    th { "Added" }
                                    th { }
                                }
                            }
                            tbody {
                                for service_user in &*service_user_rows.read() {
                                    tr {
                                        key: "{service_user.id}",
                                        td { "{service_user.name}" }
                                        td {
                                            select {
                                                class: "select select-sm w-auto",
                                                "aria-label": "Role for {service_user.name}",
                                                disabled: working,
                                                onchange: {
                                                    let service_user = service_user.clone();
                                                    move |e: Event<FormData>| onchangerole(service_user.clone(), e.value())
                                                },
                                                for role in &*sorted_roles.read() {
                                                    option {
                                                        key: "{role.id}",
                                                        value: "{role.id}",
                                                        selected: role_drafts.read().get(&service_user.id).unwrap_or(&service_user.role_id) == &role.id,
                                                        "{role.name}"
                                                    }
                                                }
                                            }
                                        }
                                        td { {service_user.created_at.strftime("%Y-%m-%d").to_string()} }
                                        td {
                                            class: "text-right",
                                            button {
                                                class: "btn btn-ghost btn-sm text-error",
                                                r#type: "button",
                                                title: "Delete service user",
                                                "aria-label": "Delete {service_user.name}",
                                                disabled: working,
                                                onclick: {
                                                    let service_user = service_user.clone();
                                                    move |_| modal.set(ServiceUserModal::Delete(service_user.clone()))
                                                },
                                                Trash { class: "h-[1.25em]" }
                                            }
                                        }
                                    }
                                }
                                if service_user_rows.read().is_empty() {
                                    tr {
                                        td {
                                            class: "text-center opacity-70",
                                            colspan: "4",
                                            "There are no service users yet"
                                        }
                                    }
                                }
                            }
                        }
                    }

                    div {
                        class: "card bg-base-200",
                        div {
                            class: "card-body",
                            h2 {
                                class: "card-title text-lg",
                                "Add service user"
                            }
                            form {
                                class: "flex flex-col gap-4",
                                onsubmit: onaddserviceuser,
                                fieldset {
                                    class: "fieldset",
                                    legend {
                                        class: "fieldset-legend",
                                        "Name"
                                    }
                                    input {
                                        class: if new_name_error.read().is_some() { "input input-error w-full" } else { "input w-full" },
                                        r#type: "text",
                                        placeholder: "Build server",
                                        "aria-label": "Service user name",
                                        disabled: working,
                                        value: "{new_name}",
                                        oninput: move |e| new_name.set(e.value()),
                                    }
                                    if let Some(reason) = &*new_name_error.read() {
                                        p {
                                            class: "label text-error whitespace-normal",
                                            "{reason}"
                                        }
                                    }
                                }
                                fieldset {
                                    class: "fieldset",
                                    legend {
                                        class: "fieldset-legend",
                                        "Role"
                                    }
                                    select {
                                        class: "select w-full",
                                        "aria-label": "Service user role",
                                        disabled: working,
                                        onchange: move |e| {
                                            if let Some(role) = sorted_roles.read().iter().find(|role| role.id.to_string() == e.value()) {
                                                new_role_id.set(role.id);
                                            }
                                        },
                                        for role in &*sorted_roles.read() {
                                            option {
                                                key: "{role.id}",
                                                value: "{role.id}",
                                                selected: new_role_id() == role.id,
                                                "{role.name}"
                                            }
                                        }
                                    }
                                    p {
                                        class: "label whitespace-normal",
                                        "To only fetch files, as most builds do, give it a role with just \"Sync the database\" and \"Download files\"."
                                    }
                                }
                                button {
                                    class: "btn btn-submit self-start",
                                    r#type: "submit",
                                    disabled: working || ServiceName::try_new(new_name.cloned()).is_err(),
                                    "Add service user"
                                }
                            }
                        }
                    }

                    h2 {
                        class: "text-2xl font-title font-bold",
                        "Tokens"
                    }
                    div {
                        class: "overflow-x-auto",
                        table {
                            class: "table",
                            thead {
                                tr {
                                    th { "Name" }
                                    th { "Service user" }
                                    th { "Made" }
                                    th { "Expires" }
                                    th { "Last used" }
                                    th { }
                                }
                            }
                            tbody {
                                for token in &*token_rows.read() {
                                    tr {
                                        key: "{token.id}",
                                        td { "{token.name}" }
                                        td { "{token.service_user}" }
                                        td { "{token.created_at}" }
                                        td {
                                            match &token.expires_at {
                                                Some(expires_at) if token.expired => rsx! {
                                                    span { class: "badge badge-error badge-sm", "Expired {expires_at}" }
                                                },
                                                Some(expires_at) => rsx! { "{expires_at}" },
                                                None => rsx! { span { class: "opacity-50", "Never" } },
                                            }
                                        }
                                        td {
                                            if let Some(last_used_at) = &token.last_used_at {
                                                "{last_used_at}"
                                            } else {
                                                span { class: "opacity-50", "Never" }
                                            }
                                        }
                                        td {
                                            class: "text-right",
                                            button {
                                                class: "btn btn-ghost btn-sm text-error",
                                                r#type: "button",
                                                "aria-label": "Revoke the {token.name} token of {token.service_user}",
                                                disabled: working,
                                                onclick: {
                                                    let token = token.clone();
                                                    move |_| modal.set(ServiceUserModal::Revoke(token.clone()))
                                                },
                                                "Revoke"
                                            }
                                        }
                                    }
                                }
                                if token_rows.read().is_empty() {
                                    tr {
                                        td {
                                            class: "text-center opacity-70",
                                            colspan: "6",
                                            "There are no tokens yet"
                                        }
                                    }
                                }
                            }
                        }
                    }

                    if let Some(chosen) = &*token_service_user.read() {
                        div {
                            class: "card bg-base-200",
                            div {
                                class: "card-body",
                                h2 {
                                    class: "card-title text-lg",
                                    "Make token"
                                }
                                form {
                                    class: "flex flex-col gap-4",
                                    onsubmit: onmaketoken,
                                    fieldset {
                                        class: "fieldset",
                                        legend {
                                            class: "fieldset-legend",
                                            "Service user"
                                        }
                                        select {
                                            class: "select w-full",
                                            "aria-label": "Service user the token is for",
                                            disabled: working,
                                            onchange: move |e| {
                                                let id = service_user_rows.read().iter().map(|service_user| service_user.id).find(|id| id.to_string() == e.value());
                                                token_service_user_id.set(id);
                                            },
                                            for service_user in &*service_user_rows.read() {
                                                option {
                                                    key: "{service_user.id}",
                                                    value: "{service_user.id}",
                                                    selected: service_user.id == chosen.id,
                                                    "{service_user.name}"
                                                }
                                            }
                                        }
                                    }
                                    fieldset {
                                        class: "fieldset",
                                        legend {
                                            class: "fieldset-legend",
                                            "Name"
                                        }
                                        input {
                                            class: if token_name_error.read().is_some() { "input input-error w-full" } else { "input w-full" },
                                            r#type: "text",
                                            placeholder: "Nightly builds",
                                            "aria-label": "Token name",
                                            disabled: working,
                                            value: "{token_name}",
                                            oninput: move |e| token_name.set(e.value()),
                                        }
                                        if let Some(reason) = &*token_name_error.read() {
                                            p {
                                                class: "label text-error whitespace-normal",
                                                "{reason}"
                                            }
                                        }
                                    }
                                    fieldset {
                                        class: "fieldset",
                                        legend {
                                            class: "fieldset-legend",
                                            "Expires after"
                                        }
                                        select {
                                            class: "select w-full",
                                            "aria-label": "Token expiry",
                                            disabled: working,
                                            onchange: move |e| token_expiry.set(e.value()),
                                            for (label, _) in EXPIRIES {
                                                option {
                                                    key: "{label}",
                                                    value: "{label}",
                                                    selected: *token_expiry.read() == label,
                                                    "{label}"
                                                }
                                            }
                                        }
                                    }
                                    button {
                                        class: "btn btn-submit self-start",
                                        r#type: "submit",
                                        disabled: working || ServiceName::try_new(token_name.cloned()).is_err(),
                                        "Make token"
                                    }
                                }
                                // Kept outside the form so Enter in the token's field can't submit another
                                if let ComponentState::TokenCreated(created) = &*component_state.read() {
                                    div {
                                        class: "alert alert-warning flex flex-col items-stretch gap-3 mt-2", role: "alert",
                                        onmounted: scroll_into_view,
                                        span { "Copy the {created.service_token.name} token now, as it can't be shown again. Anyone who has it can use the server as its service user." },
                                        label {
                                            class: "input w-full text-base-content",
                                            Key { class: "h-[1em] opacity-50" }
                                            input {
                                                class: "w-full font-mono",
                                                r#type: "text",
                                                readonly: true,
                                                autocomplete: "off",
                                                "aria-label": "The {created.service_token.name} token",
                                                value: "{created.expose_secret()}",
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

        if let ServiceUserModal::Delete(service_user) = &*modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Delete service user"
                    }
                    p {
                        class: "py-4",
                        "{service_user.name} will be permanently removed, and all its tokens will stop working immediately. This cannot be undone."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| modal.set(ServiceUserModal::None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-error",
                            r#type: "button",
                            onclick: onconfirmdelete,
                            "Delete"
                        }
                    }
                }
            }
        } else if let ServiceUserModal::Revoke(token) = &*modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Revoke token"
                    }
                    p {
                        class: "py-4",
                        "Anything using the {token.name} token of {token.service_user} will lose access immediately. This cannot be undone."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| modal.set(ServiceUserModal::None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-error",
                            r#type: "button",
                            onclick: onconfirmrevoke,
                            "Revoke"
                        }
                    }
                }
            }
        }
    }
}
