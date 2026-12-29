use common::auth::{permission::PermissionType, webhook::{Webhook, WebhookId}, webhooksettings::WebhookSettings, webhooktestresult::WebhookTestResult};
use dioxus::prelude::*;

use commonui::components::icons::{pencil::Pencil, trash::Trash};

use crate::{api::protected::{permissions::get_permissions_for_user, webhooks::{delete_webhook, get_all_webhooks, patch_webhook, post_test_webhook, post_webhook}}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, webhookfields::{WebhookFields, event_type_name, is_valid, new_webhook_settings}}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Testing(WebhookId),
    Done(String),
    Failed(String),
}

#[derive(Clone, PartialEq)]
enum WebhookModal {
    None,
    Edit(WebhookId),
    Delete(Webhook),
}

#[component]
pub fn Webhooks() -> Element {
    let mut component_state = use_signal(|| ComponentState::None);
    let login_session = use_local_storage_login_session();
    let Some(login_session) = login_session.get() else { return rsx! { }};

    let mut webhooks_resource = use_resource(move || async move {
        dioxus::Ok(get_all_webhooks().await?)
    });
    let permissions_resource = use_resource(move || async move {
        dioxus::Ok(get_permissions_for_user(login_session.user.id).await?)
    });

    let webhooks = webhooks_resource.suspend()?;
    let permissions = permissions_resource.suspend()?;

    let rows = use_memo(move || match &*webhooks.read() {
        Ok(webhooks) => webhooks.clone(),
        Err(_) => vec![],
    });

    let load_error = use_memo(move || {
        match (webhooks.read().as_ref(), permissions.read().as_ref()) {
            (Err(err), _) |
            (_, Err(err)) => Some(err.clone()),
            (_, _) => None,
        }
    });

    let mut new_settings = use_signal(new_webhook_settings);
    let mut edit_settings = use_signal(new_webhook_settings);
    let mut webhook_modal = use_signal(|| WebhookModal::None);

    let onaddwebhook = move |e: Event<FormData>| async move {
        e.prevent_default();
        component_state.set(ComponentState::Working);

        match post_webhook(new_settings.cloned()).await {
            Ok(webhook) => {
                info!("Added a webhook");
                new_settings.set(new_webhook_settings());
                component_state.set(ComponentState::Done(format!("Added the {} webhook", webhook.name)));
                webhooks_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmedit = move |_| async move {
        let WebhookModal::Edit(webhook_id) = webhook_modal.cloned() else { return; };

        webhook_modal.set(WebhookModal::None);
        component_state.set(ComponentState::Working);

        match patch_webhook(webhook_id, edit_settings.cloned()).await {
            Ok(webhook) => {
                info!("Edited a webhook");
                component_state.set(ComponentState::Done(format!("Saved the {} webhook", webhook.name)));
                webhooks_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmdelete = move |_| async move {
        let WebhookModal::Delete(webhook) = webhook_modal.cloned() else { return; };

        webhook_modal.set(WebhookModal::None);
        component_state.set(ComponentState::Working);

        match delete_webhook(webhook.id).await {
            Ok(()) => {
                info!("Deleted a webhook");
                component_state.set(ComponentState::Done(format!("Deleted the {} webhook", webhook.name)));
                webhooks_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let test_webhook = move |webhook_id: WebhookId, name: String| async move {
        component_state.set(ComponentState::Testing(webhook_id));

        component_state.set(match post_test_webhook(webhook_id).await {
            Ok(WebhookTestResult::Received { answer }) => ComponentState::Done(format!("Sent a test event to the {name} webhook, which answered {answer}")),
            Ok(WebhookTestResult::Failed { reason }) => ComponentState::Failed(format!("Sending a test event to the {name} webhook failed: {reason}")),
            Err(err) => ComponentState::Failed(err.to_string()),
        });
    };

    let can_edit = matches!(&*permissions.read(), Ok(permissions) if permissions.contains(&PermissionType::WebhookEdit));
    let working = matches!(&*component_state.read(), ComponentState::Working | ComponentState::Testing(_));

    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "Webhooks"
                }

                if let ComponentState::Failed(message) = &*component_state.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{message}" },
                    }
                }
                if let ComponentState::Done(message) = &*component_state.read() {
                    div {
                        class: "alert alert-success", role: "alert",
                        span { "{message}" },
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
                                th { "Name" }
                                th { "Address" }
                                th { "Events" }
                                th { "Branches" }
                                th { "Status" }
                                th { }
                            }
                        }
                        tbody {
                            for webhook in &*rows.read() {
                                tr {
                                    key: "{webhook.id}",
                                    td {
                                        class: "align-top",
                                        "{webhook.name}"
                                    }
                                    td {
                                        class: "align-top",
                                        code { class: "font-mono break-all", "{webhook.url}" }
                                    }
                                    td {
                                        class: "align-top",
                                        div {
                                            class: "flex flex-wrap gap-1",
                                            for event_type in &webhook.event_types {
                                                span {
                                                    key: "{event_type}",
                                                    class: "badge badge-sm badge-outline",
                                                    "{event_type_name(*event_type)}"
                                                }
                                            }
                                        }
                                    }
                                    td {
                                        class: "align-top",
                                        if webhook.branch_patterns.is_empty() {
                                            span { class: "opacity-50", "All" }
                                        } else {
                                            div {
                                                class: "flex flex-col gap-1",
                                                for branch_pattern in &webhook.branch_patterns {
                                                    code { class: "font-mono", "{branch_pattern}" }
                                                }
                                            }
                                        }
                                    }
                                    td {
                                        class: "align-top",
                                        if webhook.enabled {
                                            span { class: "badge badge-success badge-sm", "Enabled" }
                                        } else {
                                            span { class: "badge badge-warning badge-sm", "Disabled" }
                                        }
                                    }
                                    td {
                                        class: "text-right align-top whitespace-nowrap",
                                        if can_edit {
                                            button {
                                                class: "btn btn-ghost btn-sm",
                                                r#type: "button",
                                                title: "Send a test event",
                                                "aria-label": "Send a test event to {webhook.name}",
                                                disabled: working,
                                                onclick: {
                                                    let webhook_id = webhook.id;
                                                    let name = webhook.name.clone();
                                                    move |_| test_webhook(webhook_id, name.clone())
                                                },
                                                if *component_state.read() == ComponentState::Testing(webhook.id) {
                                                    span { class: "loading loading-spinner" }
                                                }
                                                "Test"
                                            }
                                            button {
                                                class: "btn btn-ghost btn-sm",
                                                r#type: "button",
                                                title: "Edit webhook",
                                                "aria-label": "Edit {webhook.name}",
                                                disabled: working,
                                                onclick: {
                                                    let webhook = webhook.clone();
                                                    move |_| {
                                                        edit_settings.set(WebhookSettings::from(&webhook));
                                                        webhook_modal.set(WebhookModal::Edit(webhook.id));
                                                    }
                                                },
                                                Pencil { class: "h-[1.25em]" }
                                            }
                                            button {
                                                class: "btn btn-ghost btn-sm text-error",
                                                r#type: "button",
                                                title: "Delete webhook",
                                                "aria-label": "Delete {webhook.name}",
                                                disabled: working,
                                                onclick: {
                                                    let webhook = webhook.clone();
                                                    move |_| webhook_modal.set(WebhookModal::Delete(webhook.clone()))
                                                },
                                                Trash { class: "h-[1.25em]" }
                                            }
                                        }
                                    }
                                }
                            }
                            if rows.read().is_empty() {
                                tr {
                                    td {
                                        class: "text-center opacity-70",
                                        colspan: "6",
                                        "There are no webhooks yet"
                                    }
                                }
                            }
                        }
                    }
                }

                if can_edit {
                    div {
                        class: "card bg-base-200",
                        div {
                            class: "card-body",
                            h2 {
                                class: "card-title text-lg",
                                "Add webhook"
                            }
                            form {
                                class: "flex flex-col gap-4",
                                onsubmit: onaddwebhook,
                                WebhookFields {
                                    settings: new_settings,
                                    disabled: working,
                                }
                                button {
                                    class: "btn btn-submit self-start",
                                    r#type: "submit",
                                    disabled: !is_valid(&new_settings.read()) || working,
                                    "Add webhook"
                                }
                            }
                        }
                    }
                } else {
                    p {
                        class: "text-sm opacity-70",
                        "You can see the webhooks, but only a role with \"Edit webhooks\" can change or test them."
                    }
                }
            }
        }

        if let WebhookModal::Edit(_) = &*webhook_modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Edit webhook"
                    }
                    div {
                        class: "flex flex-col gap-4 py-4",
                        WebhookFields {
                            settings: edit_settings,
                            disabled: false,
                        }
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| webhook_modal.set(WebhookModal::None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-submit",
                            r#type: "button",
                            disabled: !is_valid(&edit_settings.read()),
                            onclick: onconfirmedit,
                            "Save"
                        }
                    }
                }
            }
        } else if let WebhookModal::Delete(webhook) = &*webhook_modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Delete webhook"
                    }
                    p {
                        class: "py-4",
                        "The {webhook.name} webhook will be permanently removed, and no more events will be sent to it. This cannot be undone."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| webhook_modal.set(WebhookModal::None),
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
        }
    }
}
