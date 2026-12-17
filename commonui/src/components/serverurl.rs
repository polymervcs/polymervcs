use common::auth::validation::serverurl::ServerUrl as AuthServerUrl;
use dioxus::prelude::*;

use crate::components::icons::link::Link;

#[component]
pub fn ServerUrl(
    server_url: Signal<String>,
    server_url_validation: Memo<Result<AuthServerUrl, String>>,
) -> Element {
    let mut typed_server_url = use_signal(String::new);
    
    let is_filled = *server_url.read() != *typed_server_url.read();
    let is_filled_valid = is_filled && server_url_validation.read().is_ok();
    let is_filled_invalid = is_filled && server_url_validation.read().is_err();

    rsx! {
        fieldset {
            class: "fieldset",
            label {
                class: "input validator w-full",
                class: if is_filled_valid { "[--input-color:var(--color-success)]" },
                Link {
                    class: "h-[1em] opacity-50",
                }
                input {
                    class: "w-full input p-0",
                    r#type: "text",
                    name: "server url",
                    placeholder: "Server address",
                    autocapitalize: "off",
                    spellcheck: false,
                    required: true,
                    // Bound so the url can also be filled in without typing it.
                    value: "{server_url.read()}",
                    aria_invalid: is_filled_invalid,
                    oninput: move |e| {
                        e.prevent_default();
                        typed_server_url.set(e.value());
                        server_url.set(e.value());
                    },
                }
            }
            div {
                class: "validator-hint hidden m-0",
                "Enter a domain name, or an IP address for a server without TLS",
            }
        }
    }
}

// The server address as typed, or as filled in, which may not be one yet.
pub fn use_server_url_signal() -> Signal<String> {
    use_signal(String::new)
}

// The server address typed, or why it isn't one.
pub fn use_server_url_validation(server_url: Signal<String>) -> Memo<Result<AuthServerUrl, String>> {
    use_memo(move || AuthServerUrl::try_new(server_url.cloned()).map_err(|err| err.to_string()))
}
