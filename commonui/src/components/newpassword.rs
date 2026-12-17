use common::auth::{get_password_strength, Score, validation::password::Password as AuthPassword};
use dioxus::prelude::*;

use crate::components::{icons::key::Key, password::PasswordVisibleToggle};

#[component]
pub fn NewPassword(
    new_password: Signal<String>,
    new_password_validation: Memo<Result<(), String>>,
    new_password_visible: Signal<bool>,
    #[props(default = "Password".to_string())]
    placeholder: String,
    #[props(default = "new-password".to_string())]
    autocomplete: String,
) -> Element {
    let password_strength = use_memo(move || get_password_strength(&new_password.read()));
    let password_strength_class = use_memo(move || {
        match &*password_strength.read() {
            Score::Zero => "progress-error",
            Score::One => "progress-error",
            Score::Two => "progress-warning",
            Score::Three => "progress-success",
            Score::Four => "progress-success",
            _ => "progress-neutral",
        }
    });
    let password_strength_score = use_memo(move || {
        match &*password_strength.read() {
            Score::Zero => 1,
            Score::One => 2,
            Score::Two => 3,
            Score::Three => 4,
            Score::Four => 5,
            _ => 0,
        }
    });

    rsx! {
        fieldset {
            class: "fieldset ",
            label {
                class: "input validator w-full",
                Key {
                    class: "h-[1em] opacity-50",
                }
                input {
                    class: "w-full input p-0",
                    r#type: if *new_password_visible.read() { "text" } else { "password" },
                    name: "password",
                    placeholder: "{placeholder}",
                    autocomplete: "{autocomplete}",
                    required: true,
                    oninput: move |e| {
                        e.prevent_default();
                        new_password.set(e.value());
                    },
                }
                PasswordVisibleToggle {
                    password_visible: new_password_visible,
                }
            }
            div {
                class: "validator-hint hidden m-0",
                "Password is too weak",
            }
        }
        label {
            span {
                class: "label w-full text-sm",
                "Password Strength",
                progress {
                    class: "progress {password_strength_class}",
                    value: password_strength_score,
                    max: 5,
                }
            }
        }
    }
}

// The new password as typed, which may be empty.
pub fn use_new_password_signal() -> Signal<String> {
    use_signal(String::new)
}

pub fn use_new_password_visible_signal() -> Signal<bool> {
    use_signal(|| false)
}

// Whether the new password typed can be one, or why not, as for `use_password_validation`. How strong it is is only
// shown, and checked by the server.
pub fn use_new_password_validation(new_password: Signal<String>) -> Memo<Result<(), String>> {
    use_memo(move || AuthPassword::new(&new_password.read()).map(|_| ()).map_err(|err| err.to_string()))
}
