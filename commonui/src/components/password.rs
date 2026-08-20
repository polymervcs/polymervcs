use common::auth::validation::password::Password as AuthPassword;
use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};

use crate::components::icons::key::Key;

#[component]
pub fn Password(
    password: Signal<AuthPassword>,
) -> Element {
    rsx! {
        fieldset {
            class: "fieldset",
            label {
                class: "input validator w-full",
                Key {
                    class: "h-[1em] opacity-50",
                }
                input {
                    class: "w-full input p-0",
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
        }
    }
}

pub fn use_password_signal() -> Signal<AuthPassword> {
    use_signal(|| AuthPassword { password: String::new() })
}

pub fn use_password_validation(password: Signal<AuthPassword>) -> Memo<Result<(), ValidationErrors>> {
     use_memo(move || (&*password.read()).validate())
}