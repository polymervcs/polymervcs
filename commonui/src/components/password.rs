use common::auth::validation::password::Password as AuthPassword;
use dioxus::prelude::*;

use crate::components::icons::{eye::Eye, eyeslash::EyeSlash, key::Key};

#[component]
pub fn Password(
    password: Signal<String>,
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
                        password.set(e.value());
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

// The password as typed, which may be empty.
pub fn use_password_signal() -> Signal<String> {
    use_signal(String::new)
}

// Forms should set this to false when submitted, so the password isn't left on screen.
pub fn use_password_visible_signal() -> Signal<bool> {
    use_signal(|| false)
}

// Whether the password typed can be one, or why not. The form makes the `Password` itself when it's sent, as a
// `Password` can't be compared, which a memo's value must be.
pub fn use_password_validation(password: Signal<String>) -> Memo<Result<(), String>> {
    use_memo(move || AuthPassword::new(&password.read()).map(|_| ()).map_err(|err| err.to_string()))
}