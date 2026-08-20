use common::auth::validation::password::Password as AuthPassword;
use dioxus::prelude::*;

use crate::components::icons::key::Key;

#[component]
pub fn Password(
    password: Signal<AuthPassword>,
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
                        password.write().password = e.value();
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

pub fn use_password_signal() -> Signal<AuthPassword> {
    use_signal(|| AuthPassword { password: String::new() })
}