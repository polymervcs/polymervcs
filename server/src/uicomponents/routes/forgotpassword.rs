use dioxus::prelude::*;

use commonui::components::email::{Email, use_email_signal, use_email_validation};

use crate::{api::passwordreset::post_request_password_reset, uicomponents::router::Router};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Requesting,
    Requested(String),
    Failed(String),
}

#[component]
pub fn ForgotPassword() -> Element {
    let mut component_state = use_signal(|| ComponentState::None);

    let email = use_email_signal();
    let email_validation = use_email_validation(email);

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        if (&*email_validation.read()).is_err() { return; };

        component_state.set(ComponentState::Requesting);

        let email = email.cloned().email;
        match post_request_password_reset(email.clone()).await {
            Ok(()) => component_state.set(ComponentState::Requested(email)),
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
                        "Forgot your password?"
                    },
                    p {
                        class: "text-center",
                        "Enter the email address you sign in with, and we'll email you a link to choose a new password."
                    }
                }
                form {
                    class: "relative flex flex-col w-full m-auto px-16 gap-4 fieldset place-content-center",
                    onsubmit: onsubmit,
                    Email {
                        email,
                        email_validation,
                    },
                    button {
                        class: "btn btn-submit",
                        r#type: "submit",
                        disabled: (&*email_validation.read()).is_err() || *component_state.read() == ComponentState::Requesting,
                        "Send reset link"
                    }
                    Link {
                        class: "link text-center",
                        to: Router::Signin {},
                        "Back to sign in"
                    }
                    match &*component_state.read() {
                        ComponentState::None => rsx! { },
                        ComponentState::Requesting => rsx! {
                            div {
                                class: "flex items-center justify-center",
                                span { class: "loading loading-xl loading-spinner text-primary" },
                            }
                        },
                        // The same answer whether or not the email has an account, so it can't be used to find out
                        ComponentState::Requested(email) => rsx! {
                            div {
                                class: "alert alert-success", role: "alert",
                                span { "If {email} has an account here, a password reset link is on its way. It may take a few minutes to arrive." },
                            }
                        },
                        ComponentState::Failed(message) => rsx! {
                            div {
                                class: "alert alert-error", role: "alert",
                                span { "{message}" },
                            }
                        },
                    }
                }
            }
        }
    }
}
