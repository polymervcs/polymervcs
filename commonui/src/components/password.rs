use common::auth::validation::password::Password as AuthPassword;
use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};

use crate::components::icons::{eye::Eye, eyeslash::EyeSlash, key::Key};

#[component]
pub fn Password(
    password: Signal<AuthPassword>,
    password_visible: Signal<bool>,
    #[props(default = "Password".to_string())]
    placeholder: String,
    #[props(default = "current-password".to_string())]
    autocomplete: String,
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
                    r#type: if *password_visible.read() { "text" } else { "password" },
                    name: "password",
                    placeholder: "{placeholder}",
                    autocomplete: "{autocomplete}",
                    required: true,
                    oninput: move |e| {
                        e.prevent_default();
                        password.write().password = e.value();
                    },
                }
                PasswordVisibleToggle {
                    password_visible,
                }
            }
        }
    }
}

#[component]
pub fn PasswordVisibleToggle(
    password_visible: Signal<bool>,
) -> Element {
    let visible = *password_visible.read();
    rsx! {
        button {
            class: "cursor-pointer opacity-50 hover:opacity-100",
            r#type: "button",
            "aria-label": if visible { "Hide password" } else { "Show password" },
            "aria-pressed": visible,
            onclick: move |e| {
                e.prevent_default();
                password_visible.toggle();
            },
            if visible {
                EyeSlash {
                    class: "h-[1em]",
                }
            } else {
                Eye {
                    class: "h-[1em]",
                }
            }
        }
    }
}

pub fn use_password_signal() -> Signal<AuthPassword> {
    use_signal(|| AuthPassword { password: String::new() })
}

// Forms should set this to false when submitted, so the password isn't left on screen.
pub fn use_password_visible_signal() -> Signal<bool> {
    use_signal(|| false)
}

pub fn use_password_validation(password: Signal<AuthPassword>) -> Memo<Result<(), ValidationErrors>> {
     use_memo(move || (&*password.read()).validate())
}