use common::auth::signin::Signin;
use dioxus::prelude::*;
use validator::Validate;

use commonui::components::{newemail::NewEmail, newpassword::NewPassword};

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
    let email = use_signal(|| String::new());
    let password = use_signal(|| String::new());
    
    let signin = use_memo(move || Signin { email: email.cloned(), password: password.cloned()});
    
    let validation = use_memo(move || { 
        (&*signin.read()).validate() 
    });

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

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
                    NewEmail {
                        email,
                    },
                    NewPassword {
                        password,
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