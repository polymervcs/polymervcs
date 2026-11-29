use dioxus::prelude::*;

use commonui::components::{newpassword::{NewPassword, use_new_password_validation, use_new_password_visible_signal}, password::use_password_signal};

use crate::{api::passwordreset::post_reset_password, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, router::Router}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Resetting,
    Failed(String),
}

#[component]
pub fn ResetPassword(token: String) -> Element {
    let navigator = use_navigator();
    let mut local_storage_login_session = use_local_storage_login_session();

    let mut component_state = use_signal(|| ComponentState::None);
    
    let new_password = use_password_signal();
    let mut new_password_visible = use_new_password_visible_signal();
    let new_password_validation = use_new_password_validation(new_password);
    
    let onsubmit = move |e: Event<FormData>| {
        let token = token.clone();
        async move {
            e.prevent_default();
            new_password_visible.set(false);

            let Ok(_) = &*new_password_validation.read() else { return; };

            component_state.set(ComponentState::Resetting);

            match post_reset_password(token, new_password.cloned().password).await {
                Ok(login_session) => {
                    info!("Password reset, signing in");
                    local_storage_login_session.set(Some(login_session));
                    navigator.replace(Router::Home {});
                },
                Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
            }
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
                        "Reset your password"
                    },
                    p {
                        class: "text-center",
                        "Choose a new password for your account. This signs you out everywhere else."
                    }
                }
                form {
                    class: "relative flex flex-col w-full m-auto px-16 gap-4 fieldset place-content-center",
                    onsubmit: onsubmit,
                    NewPassword {
                        new_password,
                        new_password_validation,
                        new_password_visible,
                    },
                    button {
                        class: "btn btn-submit",
                        r#type: "submit",
                        disabled: (&*new_password_validation.read()).is_err() || *component_state.read() == ComponentState::Resetting,
                        "Set password"
                    }
                    if let ComponentState::Resetting = &*component_state.read() {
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