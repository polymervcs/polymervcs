use dioxus::prelude::*;

use commonui::components::icons::{arrowpath::ArrowPath, clipboard::Clipboard, eye::Eye, eyeslash::EyeSlash};

use crate::{api::protected::webhooks::{WebhookEventUrl, get_webhook_urls, post_rotate_webhook_secret}, uicomponents::hooks::uselocalstorageloginsession::use_local_storage_login_session};

const COPY_TO_CLIPBOARD_SCRIPT: &str = r#"
    const text = await dioxus.recv();
    try {
        await navigator.clipboard.writeText(text);
        return true;
    } catch {
        const textarea = document.createElement("textarea");
        textarea.value = text;
        document.body.appendChild(textarea);
        textarea.select();
        const copied = document.execCommand("copy");
        textarea.remove();
        return copied;
    }
"#;

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Failed(String),
}

#[derive(Debug, Clone, Copy, PartialEq)]
enum CopyState {
    None,
    Copied,
    Failed,
}

async fn copy_to_clipboard(text: &str) -> bool {
    let eval = document::eval(COPY_TO_CLIPBOARD_SCRIPT);
    if eval.send(text).is_err() { return false; }
    eval.join::<bool>().await.unwrap_or(false)
}

#[component]
fn WebhookEventRow(event: WebhookEventUrl, last_event_copy: Signal<Option<(String, CopyState)>>) -> Element {
    let copy_state = match &*last_event_copy.read() {
        Some((path, copy_state)) if *path == event.path => *copy_state,
        _ => CopyState::None,
    };

    let oncopyurl = {
        let event = event.clone();
        move |_| {
            let event = event.clone();
            async move {
                let copy_state = match copy_to_clipboard(&event.url).await {
                    true => CopyState::Copied,
                    false => CopyState::Failed,
                };
                last_event_copy.set(Some((event.path, copy_state)));
            }
        }
    };

    rsx! {
        tr {
            td {
                class: "align-top",
                div {
                    class: "flex flex-col gap-1",
                    code { class: "font-mono", "{event.path}" }
                    code { class: "font-mono text-sm opacity-70 break-all", "{event.url}" }
                    if copy_state == CopyState::Failed {
                        span { class: "text-sm", "Could not copy it. Select the URL and copy it by hand." }
                    }
                }
            }
            td {
                class: "text-right align-top whitespace-nowrap",
                button {
                    class: "btn btn-sm",
                    r#type: "button",
                    "aria-label": "Copy URL for {event.path}",
                    onclick: oncopyurl,
                    Clipboard { class: "h-[1.25em]" }
                    if copy_state == CopyState::Copied { "Copied" } else { "Copy URL" }
                }
            }
        }
    }
}

#[component]
pub fn Webhooks() -> Element {
    let mut component_state = use_signal(|| ComponentState::None);
    let login_session = use_local_storage_login_session();
    if login_session.get().is_none() { return rsx! { }; }

    let webhook_urls_resource = use_resource(move || async move {
        dioxus::Ok(get_webhook_urls().await?)
    });
    let webhook_urls = webhook_urls_resource.suspend()?;

    let mut rotate_modal_open = use_signal(|| false);
    let mut new_secret = use_signal(|| None::<String>);
    let mut secret_visible = use_signal(|| false);
    let mut copy_state = use_signal(|| CopyState::None);
    let last_event_copy = use_signal(|| None::<(String, CopyState)>);

    let onconfirmrotate = move |_| async move {
        rotate_modal_open.set(false);
        new_secret.set(None);
        secret_visible.set(false);
        copy_state.set(CopyState::None);
        component_state.set(ComponentState::Working);

        match post_rotate_webhook_secret().await {
            Ok(secret) => {
                info!("Rotated the webhook secret");
                new_secret.set(Some(secret));
                component_state.set(ComponentState::None);
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let oncopysecret = move |_| async move {
        let Some(secret) = new_secret.cloned() else { return; };

        copy_state.set(match copy_to_clipboard(&secret).await {
            true => CopyState::Copied,
            false => CopyState::Failed,
        });
    };

    let working =*component_state.read() == ComponentState::Working;

    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 max-w-3xl mx-auto p-8",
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
                match &*webhook_urls.read() {
                    Err(err) => rsx! {
                        div {
                            class: "alert alert-error", role: "alert",
                            span { "{err}" },
                        }
                    },
                    Ok(urls) => rsx! {
                        div {
                            class: "flex flex-col gap-2",
                            h2 {
                                class: "text-lg font-bold",
                                "Destination"
                            }
                            code { class: "font-mono break-all", "{urls.base}" }
                            p {
                                class: "text-sm opacity-70",
                                "Set by the BASE_URL server setting. Each event is sent to its own path under this URL."
                            }
                        }
                    },
                }

                div {
                    class: "card bg-base-200",
                    div {
                        class: "card-body",
                        h2 {
                            class: "card-title text-lg",
                            "Signing secret"
                        }
                        p {
                            class: "text-sm opacity-70",
                            "A secret is only ever shown once, right after it is rotated, so rotate it to get one for your receiver."
                        }
                        if let Some(secret) = &*new_secret.read() {
                            div {
                                class: "alert alert-success", role: "alert",
                                div {
                                    class: "flex flex-col gap-2 min-w-0",
                                    span { "Your new secret. Copy it now, it will not be shown again." }
                                    code {
                                        class: "font-mono break-all",
                                        if *secret_visible.read() { "{secret}" } else { {"•".repeat(secret.len())} }
                                    }
                                    div {
                                        class: "flex flex-wrap gap-2",
                                        button {
                                            class: "btn btn-sm",
                                            r#type: "button",
                                            "aria-pressed": *secret_visible.read(),
                                            onclick: move |_| secret_visible.toggle(),
                                            if *secret_visible.read() {
                                                EyeSlash { class: "h-[1.25em]" }
                                                "Hide"
                                            } else {
                                                Eye { class: "h-[1.25em]" }
                                                "Reveal"
                                            }
                                        }
                                        button {
                                            class: "btn btn-sm",
                                            r#type: "button",
                                            onclick: oncopysecret,
                                            Clipboard { class: "h-[1.25em]" }
                                            if *copy_state.read() == CopyState::Copied { "Copied" } else { "Copy to Clipboard" }
                                        }
                                    }
                                    if *copy_state.read() == CopyState::Failed {
                                        span { "Could not copy it. Reveal the secret, select it and copy it by hand." }
                                    }
                                }
                            }
                        }
                        button {
                            class: "btn btn-submit self-start",
                            r#type: "button",
                            disabled: working,
                            onclick: move |_| rotate_modal_open.set(true),
                            ArrowPath { class: "h-[1.25em]" }
                            "Rotate secret"
                        }
                    }
                }

                if let Ok(urls) = &*webhook_urls.read() {
                    div {
                        class: "flex flex-col gap-2",
                        h2 {
                            class: "text-lg font-bold",
                            "Events"
                        }
                        div {
                            class: "overflow-x-auto",
                            table {
                                class: "table",
                                tbody {
                                    for event in &urls.events {
                                        WebhookEventRow {
                                            key: "{event.path}",
                                            event: event.clone(),
                                            last_event_copy,
                                        }
                                    }
                                }
                            }
                        }
                    }
                }

                div {
                    class: "flex flex-col gap-2",
                    h2 {
                        class: "text-lg font-bold",
                        "Verifying deliveries"
                    }
                    p {
                        class: "text-sm opacity-70",
                        "Each delivery is a JSON POST. Compute the HMAC-SHA256 of the X-PVCS-Timestamp header, a \".\", the event's path as listed above, a \".\", and the raw request body, using the secret as the key. Its lowercase hex, prefixed with \"sha256=\", must match the X-PVCS-Signature header. Reject deliveries with an old timestamp."
                    }
                    p {
                        class: "text-sm opacity-70",
                        "Each delivery is attempted up to 5 times. Deliveries still waiting when the server restarts are lost."
                    }
                }
            }
        }

        if *rotate_modal_open.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Rotate webhook secret"
                    }
                    p {
                        class: "py-4",
                        "Deliveries will be signed with the new secret straight away, so your receiver will reject them until you give it the new one. This cannot be undone."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| rotate_modal_open.set(false),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-error",
                            r#type: "button",
                            onclick: onconfirmrotate,
                            "Rotate"
                        }
                    }
                }
            }
        }
    }
}
