use common::auth::{get_password_strength, Score, validation::password::Password as AuthPassword};
use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};

use crate::components::{icons::key::Key, password::PasswordVisibleToggle};

#[component]
pub fn NewPassword(
    new_password: Signal<AuthPassword>,
    new_password_validation: Memo<Result<(), ValidationErrors>>,
    new_password_visible: Signal<bool>,
    #[props(default = "Password".to_string())]
    placeholder: String,
    #[props(default = "new-password".to_string())]
    autocomplete: String,
) -> Element {
    let password_strength = use_memo(move || get_password_strength(&new_password.read().password));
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
                        new_password.write().password = e.value();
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

pub fn use_new_password_signal() -> Signal<AuthPassword> {
    use_signal(|| AuthPassword { password: String::new() })
}

pub fn use_new_password_visible_signal() -> Signal<bool> {
    use_signal(|| false)
}

pub fn use_new_password_validation(new_password: Signal<AuthPassword>) -> Memo<Result<(), ValidationErrors>> {
    use_memo(move || (&*new_password.read()).validate())
}
