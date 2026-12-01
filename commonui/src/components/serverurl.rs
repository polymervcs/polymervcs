use common::auth::validation::serverurl::ServerUrl as AuthServerUrl;
use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};

use crate::components::icons::link::Link;

#[component]
pub fn ServerUrl(
    server_url: Signal<AuthServerUrl>,
    server_url_validation: Memo<Result<(), ValidationErrors>>,
) -> Element {
    let mut typed_server_url = use_signal(String::new);
    
    let is_filled = server_url.read().server_url != *typed_server_url.read();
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
                    value: "{server_url.read().server_url}",
                    aria_invalid: is_filled_invalid,
                    oninput: move |e| {
                        e.prevent_default();
                        typed_server_url.set(e.value());
                        server_url.write().server_url = e.value();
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

pub fn use_server_url_signal() -> Signal<AuthServerUrl> {
    use_signal(|| AuthServerUrl { server_url: String::new() })
}

pub fn use_server_url_validation(server_url: Signal<AuthServerUrl>) -> Memo<Result<(), ValidationErrors>> {
    use_memo(move || (&*server_url.read()).validate())
}
