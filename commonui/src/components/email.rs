use common::auth::validation::email::Email as AuthEmail;
use dioxus::prelude::*;

use crate::components::icons::mail::Mail;

#[component]
pub fn Email(
    email: Signal<String>,
    email_validation: Memo<Result<AuthEmail, String>>,
) -> Element {
    rsx! {
        fieldset {
            class: "fieldset",
            label {
                class: "input validator w-full",
                Mail {
                    class: "h-[1em] opacity-50",
                }
                input {
                    class: "w-full input p-0",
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
                class: "validator-hint hidden m-0",
                "Enter a valid email address",
            }
        }
    }
}

// The email address as typed, which may not be one yet.
pub fn use_email_signal() -> Signal<String> {
    use_signal(String::new)
}

// The email address typed, or why it isn't one.
pub fn use_email_validation(email: Signal<String>) -> Memo<Result<AuthEmail, String>> {
    use_memo(move || AuthEmail::new(&email.read()).map_err(|err| err.to_string()))
}