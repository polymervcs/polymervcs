use std::rc::Rc;

use common::auth::signin::{Score, Signin, get_password_strength};
use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};
use web_sys::HtmlInputElement;

use crate::{api::init::post_init, uicomponents::{icons::{key::Key, mail::Mail}, router::Router}};

#[derive(Debug)]
enum ComponentState {
    None,
    Creating,
    Failed(String),
}

#[component]
pub fn Init() -> Element {
    let navigator = use_navigator();
    
    let mut component_state = use_signal(|| ComponentState::None);
    let mut signin = use_signal(|| Signin { email: String::new(), password: String::new()});
    
    let mut email_input: Signal<Option<HtmlInputElement>> = use_signal(|| None);
    let mut password_input: Signal<Option<HtmlInputElement>> = use_signal(|| None);
    
    let validation = use_memo(move || { 
        (&*signin.read()).validate() 
    });
    use_effect(move || {
        set_invalidity(&*email_input.read(), &*validation.read(), "email", "Please enter a valid email");
    });
    use_effect(move || { 
        set_invalidity(&*password_input.read(), &*validation.read(), "password", "Please enter a strong password");
    });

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

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        if let Some(password_input) = &*password_input.read() {
            password_input.report_validity();
        }

        let Ok(_) = &*validation.read() else { return; };
        
        component_state.set(ComponentState::Creating);
        
        match post_init(signin.cloned()).await {
            Ok(()) => { navigator.replace(Router::Signin {}); },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let component_state = &*component_state.read();

    rsx! {
        div {
            class: "bg-base-100 min-w-screen min-h-screen",
            div {
                class: "prose flex flex-col align-center mx-auto",
                div {
                    br { },
                    h1 { 
                        class: "text-center font-title font-bold",
                        "Welcome to PolymerVCS"
                    },
                    p {
                        class: "text-center",
                        "Create the Owner account to get started." 
                    },
                }
                form { 
                    class: "relative flex flex-col w-full m-auto px-16 gap-4 fieldset place-content-center",
                    onsubmit: onsubmit,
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
                    button {
                        class: "btn btn-submit",
                        r#type: "submit",
                        "Create Owner" 
                    }
                    if let ComponentState::Creating = component_state {
                        div {
                            class: "absolute flex overflow-x-auto items-center justify-center left-16 right-16 -bottom-12",
                            span { class: "loading loading-xl loading-spinner text-primary" },
                        }
                    }
                    if let ComponentState::Failed(message) = component_state {
                        div {
                            class: "absolute alert alert-error left-16 right-16 -bottom-16", role: "alert",
                            span { "{message}" },
                        }
                    }
                }
            }
        }
    }
}

fn set_invalidity(
    input: &Option<HtmlInputElement>,
    validation: &Result<(), ValidationErrors>,
    error_key: &str,
    custom_validity: &str,
) {
    let Some(input) = input else { return; };
    
    let has_matching_errors =  if let Err(errors) = validation
        && errors.field_errors().iter().any(|e| e.0 == error_key && !e.1.is_empty()) { true } else { false };

    if has_matching_errors {
        input.set_custom_validity(custom_validity);
    } else {
        input.set_custom_validity("");
    };   
}

#[cfg(feature = "web")]
fn get_input(mounted_data: Rc<MountedData>) -> Option<HtmlInputElement> {
    use dioxus::web::WebEventExt;
    use web_sys::wasm_bindgen::JsCast;

    let element = mounted_data.as_web_event();
    element.dyn_into::<HtmlInputElement>().ok()
}

#[cfg(not(feature = "web"))]
fn get_input(_: Rc<MountedData>) -> Option<HtmlInputElement> {
    None
}