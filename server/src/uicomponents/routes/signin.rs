use dioxus::prelude::*;

use commonui::components::{email::{Email, use_email_signal, use_email_validation}, password::{Password, use_password_signal, use_password_validation, use_password_visible_signal}};

use crate::{api::{passwordreset::get_can_request_password_reset, signin::post_signin}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, router::Router}};

#[derive(Debug)]
enum ComponentState {
    None,
    Creating,
    Failed(String),
}

#[component]
pub fn Signin() -> Element {    
    let navigator = use_navigator();
    let mut local_storage_login_session = use_local_storage_login_session();

    let mut component_state = use_signal(|| ComponentState::None);
    
    // Only offered when the server can email the reset link
    let can_request_password_reset = use_resource(get_can_request_password_reset);
    let can_request_password_reset = use_memo(move || matches!(&*can_request_password_reset.read(), Some(Ok(true))));

    let email = use_email_signal();
    let password = use_password_signal();
    let mut password_visible = use_password_visible_signal();
    
    let email_validation = use_email_validation(email);
    let password_validation = use_password_validation(password);
    let has_any_validation_errors = use_memo(move || {
        (&*email_validation.read()).is_err()
        || (&*password_validation.read()).is_err()
    });

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();
        password_visible.set(false);
        
        if (&*email_validation.read()).is_err() { return; };
        if (&*password_validation.read()).is_err() { return; };

        component_state.set(ComponentState::Creating);
        
        match post_signin(email.cloned().email, password.cloned().password).await {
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
                        email,
                        email_validation,
                    },
                    Password { 
                        password,
                        password_visible,
                    },           
                    button {
                        class: "btn btn-submit",
                        r#type: "submit",
                        disabled: &*has_any_validation_errors.read(),
                        "Sign in" 
                    },
                    if *can_request_password_reset.read() {
                        Link {
                            class: "link text-center",
                            to: Router::ForgotPassword {},
                            "Forgot your password?"
                        }
                    }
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