use common::auth::validation::email::Email as AuthEmail;
use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};

use crate::components::icons::mail::Mail;

#[component]
pub fn Email(
    email: Signal<AuthEmail>,
    email_validation: Memo<Result<(), ValidationErrors>>,
) -> Element {
    rsx! {
        fieldset {
            class: "fieldset ",
            label {
                class: "input w-full",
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
                        email.write().email = e.value();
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

pub fn use_email_signal() -> Signal<AuthEmail>{
    use_signal(|| AuthEmail { email: String::new() })
}

pub fn use_email_validation(email: Signal<AuthEmail>) -> Memo<Result<(), ValidationErrors>> {
    use_memo(move || (&*email.read()).validate())
}