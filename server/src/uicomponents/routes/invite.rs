use common::auth::acceptinvite::AcceptInvite;
use dioxus::prelude::*;
use validator::Validate;
use web_sys::HtmlInputElement;

use crate::{api::invite::post_accept_invite, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, newpassword::NewPassword, router::Router, util::set_invalidity}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Accepting,
    Failed(String),
}

#[component]
pub fn Invite(token: String) -> Element {
    let navigator = use_navigator();
    let mut local_storage_login_session = use_local_storage_login_session();

    let mut component_state = use_signal(|| ComponentState::None);
    let password = use_signal(|| String::new());
    let accept_invite = use_signal(|| AcceptInvite { password: String::new(), token, });
    
    let password_input: Signal<Option<HtmlInputElement>> = use_signal(|| None);
    
    let validation = use_memo(move || { 
        (&*accept_invite.read()).validate() 
    });
    use_effect(move || { 
        set_invalidity(&*password_input.read(), &*validation.read(), "password", "Please enter your password");
    });

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        let Ok(_) = &*validation.read() else { return; };

        component_state.set(ComponentState::Accepting);

        match post_accept_invite(accept_invite.cloned()).await {
            Ok(login_session) => {
                info!("Invite accepted, signing in");
                local_storage_login_session.set(Some(login_session));
                navigator.replace(Router::Home {});
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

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
                        "Choose a password to finish setting up your account."
                    }
                }
                form {
                    class: "relative flex flex-col w-full m-auto px-16 gap-4 fieldset place-content-center",
                    onsubmit: onsubmit,
                    NewPassword {
                        password,
                        password_input,
                    },
                    button {
                        class: "btn btn-submit",
                        r#type: "submit",
                        disabled: (&*validation.read()).is_err() || *component_state.read() == ComponentState::Accepting,
                        "Set password"
                    }
                    if let ComponentState::Accepting = &*component_state.read() {
                        div {
                            class: "absolute flex overflow-x-auto items-center justify-center left-16 right-16 -bottom-12",
                            span { class: "loading loading-xl loading-spinner text-primary" },
                        }
                    }
                    if let ComponentState::Failed(message) = &*component_state.read() {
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