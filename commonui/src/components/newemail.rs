use dioxus::prelude::*;

use crate::components::icons::mail::Mail;

#[component]
pub fn NewEmail(
    email: Signal<String>,
) -> Element {
    rsx! {
        fieldset {
            class: "fieldset ",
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
                    oninput: move |e| {
                        e.prevent_default();
                        email.set(e.value());
                    },
                }
            }
            div {
                class: "validator-hint hidden",
                "Enter a valid email address",
            }
        }
    }
}
