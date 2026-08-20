use common::auth::wire::signin::Signin;
use dioxus::prelude::*;

use commonui::components::{email::{Email, use_email_signal, use_email_validation}, newpassword::{NewPassword, use_new_password_signal, use_new_password_validation}};

use crate::{api::init::post_init, uicomponents::router::Router};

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
    let email = use_email_signal();
    let new_password = use_new_password_signal();

    let email_validation = use_email_validation(email);
    let new_password_validation = use_new_password_validation(new_password);

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        if (&*new_password_validation.read()).is_err() { return; };
        
        component_state.set(ComponentState::Creating);
        
        let signin = Signin {
            email: email.cloned().email,
            password: new_password.cloned().password,
        };
        match post_init(signin).await {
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
                    Email {
                        email,
                        email_validation,
                    },
                    NewPassword {
                        new_password,
                        new_password_validation,
                    },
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