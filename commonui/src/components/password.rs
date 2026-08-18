use dioxus::prelude::*;

use crate::components::icons::key::Key;

#[component]
pub fn Password(
    password: Signal<String>,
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
