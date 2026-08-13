use common::auth::signin::{Score, Signin, get_password_strength};
use dioxus::prelude::*;
use web_sys::HtmlInputElement;
 
use crate::{util::get_input, uicomponents::icons::key::Key};

#[component]
pub fn NewPassword(
    signin: Signal<Signin>,
    password_input: Signal<Option<HtmlInputElement>>,
) -> Element {
    let password_strength = use_memo(move || get_password_strength(&(&*signin.read()).password));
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
                    class: "w-full",
                    r#type: "password",
                    name: "password",
                    placeholder: "Password",
                    required: true,
                    onmounted: move |e| {
                        let Some(element) = get_input(e.data()) else { return; };
                        password_input.set(Some(element));
                    },
                    oninput: move |e| {
                        e.prevent_default();
                        signin.write().password = e.value();
                    },
                }
            }
            div {
                class: "validator-hint hidden",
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