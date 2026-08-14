use dioxus::prelude::*;
use web_sys::HtmlInputElement;

use crate::{uicomponents::icons::key::Key, util::get_input};

#[component]
pub fn Password(
    password: Signal<String>,
    password_input: Signal<Option<HtmlInputElement>>,
) -> Element {
    rsx! {
        fieldset {
            class: "fieldset ",
            label {
                class: "input w-full",
                Key {
                    class: "h-[1em] opacity-50",                    
                }
                input {
                    class: "w-full",
                    r#type: "password",
                    name: "password",
                    placeholder: "Password",
                    required: true,
                    onmounted: move |e| {
                        let Some(element) = get_input(e.data()) else { return; };
                        password_input.set(Some(element));
                    },
                    oninput: move |e| {
                        e.prevent_default();
                        password.set(e.value());
                    },
                }
            }
            div {
                class: "validator-hint hidden",
                "Enter a valid password",
            }
        }
    }
}