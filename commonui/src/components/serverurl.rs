use common::auth::validation::serverurl::ServerUrl as AuthServerUrl;
use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};

use crate::components::icons::link::Link;

#[component]
pub fn ServerUrl(
    server_url: Signal<AuthServerUrl>,
    server_url_validation: Memo<Result<(), ValidationErrors>>,
) -> Element {
    rsx! {
        fieldset {
            class: "fieldset",
            label {
                class: "input validator w-full",
                Link {
                    class: "h-[1em] opacity-50",
                }
                input {
                    class: "w-full input p-0",
                    r#type: "url",
                    name: "server url",
                    placeholder: "Server URL",
                    required: true,
                    oninput: move |e| {
                        e.prevent_default();
                        server_url.write().server_url = e.value();
                    },
                }
            }
            div {
                class: "validator-hint hidden m-0",
                "Enter a valid url",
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
