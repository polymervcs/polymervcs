use common::auth::signin::Signin;
use dioxus::prelude::*;
use web_sys::HtmlInputElement;

use crate::{uicomponents::icons::mail::Mail, util::get_input};

#[component]
pub fn NewEmail(
    signin: Signal<Signin>,
    email_input: Signal<Option<HtmlInputElement>>,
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
                    onmounted: move |e| {
                        let Some(element) = get_input(e.data()) else { return; };
                        let value = element.value();
                        if value != "" {
                            signin.write().email = value;
                        }
                        email_input.set(Some(element));
                    },
                    oninput: move |e| {
                        e.prevent_default();
                        signin.write().email = e.value();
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