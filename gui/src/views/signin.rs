use common::{auth::loginsession::LoginSession, localconfig::localconfig::SignInState, pvcserror::PVCSError};
use commonui::components::{email::{Email, use_email_signal, use_email_validation}, password::{Password, use_password_signal, use_password_validation}, serverurl::{ServerUrl, use_server_url_signal, use_server_url_validation}};
use dioxus::prelude::*;

use crate::localconfig::use_local_config;

#[derive(Debug)]
enum ComponentState {
    None,
    SigningIn,
    Result(Result<LoginSession, PVCSError>),
}

#[component]
pub fn signin() -> Element {
    let mut local_config = use_local_config();

    let mut component_state = use_signal(|| ComponentState::None);

    let server_url = use_server_url_signal();
    let email = use_email_signal();
    let password = use_password_signal();
    
    let server_url_validation = use_server_url_validation(server_url);
    let email_validation = use_email_validation(email);
    let password_validation = use_password_validation(password);
    let has_any_validation_errors = use_memo(move || {
        (&*server_url_validation.read()).is_err()
        || (&*email_validation.read()).is_err()
        || (&*password_validation.read()).is_err()
    });

    let onsubmit = move |e: Event<FormData>| {
        async move {
            use common::{auth::wire::signin::Signin, client::signin::signin};
            e.prevent_default();
            if *has_any_validation_errors.read() { return ;}

            component_state.set(ComponentState::SigningIn);

            let sign_in = Signin {
                email: email.cloned().email,
                password: password.cloned().password,
            };
            let sign_in_result = signin(&*server_url.read(), &sign_in).await;


            component_state.set(ComponentState::Result(sign_in_result));

            let ComponentState::Result(Ok(session)) = &*component_state.read() else { return; };
            let session = session.clone();

            let user_id = session.user.id.clone();
            let selected = local_config.read().servers.get(&user_id)
                .and_then(|servers| servers.iter().next())
                .cloned();

            let mut local_config = local_config.write();
            local_config.sessions.insert(user_id.clone(), session);
            local_config.sign_in_state = Some(SignInState::SignedIn(user_id, selected));
        }
    };

    let sign_in_state = &*component_state.read();

    rsx! {
        div { class: "bg-base-100",
            div {
                class: "prose flex flex-col min-w-screen min-h-screen m-auto justify-center",
                h1 { 
                    class: "text-center font-title font-bold",
                    "PolymerVCS"
                },
                form {
                    class: "px-16 gap-4",
                    onsubmit: onsubmit,
                    ServerUrl {
                        server_url,
                        server_url_validation,
                    },
                    Email {
                        email,
                        email_validation
                    },
                    Password {
                        password,
                    },
                    button {
                        class: "btn btn-submit w-full",
                        r#type: "submit",
                        disabled: &*has_any_validation_errors.read(),
                        "Submit",
                    },
                    if let ComponentState::SigningIn = sign_in_state {
                        div {
                            class: "absolute flex overflow-x-auto items-center justify-center left-16 right-16 -bottom-12",
                            span {
                                class: "loading loading-xl loading-spinner text-primary"
                            },
                        },
                    }
                    if let ComponentState::Result(Err(_)) = sign_in_state {
                        div {
                            class: "absolute alert alert-error left-16 right-16 -bottom-16", role: "alert",
                            span {
                                "Sign in Failed. Please check your username and password."
                            },
                        },
                    }
                }
            }
        }        
    }
}