use dioxus::prelude::*;
use validator::{Validate, ValidationErrors};
use web_sys::HtmlInputElement;

use crate::{api::signin::post_signin, uicomponents::{email::Email, hooks::uselocalstorageloginsession::use_local_storage_login_session, password::Password, router::Router}};

#[derive(Debug)]
enum ComponentState {
    None,
    Creating,
    Failed(String),
}

#[component]
pub fn Signin() -> Element {
    use common::auth::signin::Signin;
    
    let navigator = use_navigator();
    let mut local_storage_login_session = use_local_storage_login_session();

    let mut component_state = use_signal(|| ComponentState::None);
    let signin = use_signal(|| Signin { email: String::new(), password: String::new()});
    
    let email_input: Signal<Option<HtmlInputElement>> = use_signal(|| None);
    let password_input: Signal<Option<HtmlInputElement>> = use_signal(|| None);
    
    let validation = use_memo(move || { 
        (&*signin.read()).validate() 
    });
    use_effect(move || {
        set_invalidity(&*email_input.read(), &*validation.read(), "email", "Please enter your email");
    });
    use_effect(move || { 
        set_invalidity(&*password_input.read(), &*validation.read(), "password", "Please enter your password");
    });

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        if let Some(password_input) = &*password_input.read() {
            password_input.report_validity();
        }

        let Ok(_) = &*validation.read() else { return; };
        
        component_state.set(ComponentState::Creating);
        
        match post_signin(signin.cloned()).await {
            Ok(login_session) => {
                info!("Updating local_storage_login_session");
                local_storage_login_session.set(Some(login_session));
                navigator.replace(Router::Home {}); 
            },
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
                        "PolymerVCS"
                    },
                }
                form { 
                    class: "relative flex flex-col w-full m-auto px-16 gap-4 fieldset place-content-center",
                    onsubmit: onsubmit,
                    Email { 
                        signin,
                        email_input,
                    },
                    Password { 
                        signin,
                        password_input,
                    },           
                    button {
                        class: "btn btn-submit",
                        r#type: "submit",
                        "Sign in" 
                    },
                    if let ComponentState::Creating = component_state {
                        div {
                            class: "absolute flex overflow-x-auto items-center justify-center left-16 right-16 -bottom-12",
                            span { class: "loading loading-xl loading-spinner text-primary" },
                        },
                    }
                    if let ComponentState::Failed(message) = component_state {
                        div {
                            class: "absolute alert alert-error left-16 right-16 -bottom-16", role: "alert",
                            span { "{message}" },
                        },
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