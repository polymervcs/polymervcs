use common::auth::{acceptinvite::AcceptInvite, signin::{Score, get_password_strength}};
use dioxus::prelude::*;
use validator::Validate;

use crate::{api::invite::{post_accept_invite, post_invite}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, icons::key::Key, router::Router}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Accepting,
    Failed(String),
}

/// Where an invited user redeems the single use token they were emailed and
/// chooses their own password. Reached without being signed in.
#[component]
pub fn Invite(token: String) -> Element {
    let navigator = use_navigator();
    let mut local_storage_login_session = use_local_storage_login_session();

    let mut component_state = use_signal(|| ComponentState::None);
    let mut accept = use_signal({
        let token = token.clone();
        move || AcceptInvite { token: token.clone(), password: String::new() }
    });

    let invite_email = use_resource(move || {
        let token = token.clone();
        async move { post_invite(token).await }
    });

    let validation = use_memo(move || (&*accept.read()).validate());
    let password_strength = use_memo(move || get_password_strength(&(&*accept.read()).password));

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();

        let Ok(_) = &*validation.read() else { return; };

        component_state.set(ComponentState::Accepting);

        match post_accept_invite(accept.cloned()).await {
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
                    match &*invite_email.read() {
                        Some(Ok(email)) => rsx! {
                            p {
                                class: "text-center",
                                "Choose a password for {email} to finish setting up your account."
                            }
                        },
                        Some(Err(err)) => rsx! {
                            div {
                                class: "alert alert-error mx-16", role: "alert",
                                span { "{err}" },
                            }
                        },
                        None => rsx! {
                            div {
                                class: "flex items-center justify-center",
                                span { class: "loading loading-xl loading-spinner text-primary" },
                            }
                        },
                    }
                }
                if matches!(&*invite_email.read(), Some(Ok(_))) {
                    form {
                        class: "relative flex flex-col w-full m-auto px-16 gap-4 fieldset place-content-center",
                        onsubmit: onsubmit,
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
                                    value: "{accept.read().password}",
                                    oninput: move |e| {
                                        e.prevent_default();
                                        accept.write().password = e.value();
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
                                    class: "progress {password_strength_class(&password_strength.read())}",
                                    value: password_strength_score(&password_strength.read()),
                                    max: 5,
                                }
                            }
                        }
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
}

fn password_strength_class(password_strength: &Score) -> &'static str {
    match password_strength {
        Score::Zero => "progress-error",
        Score::One => "progress-error",
        Score::Two => "progress-warning",
        Score::Three => "progress-success",
        Score::Four => "progress-success",
        _ => "progress-neutral",
    }
}

fn password_strength_score(password_strength: &Score) -> i64 {
    match password_strength {
        Score::Zero => 1,
        Score::One => 2,
        Score::Two => 3,
        Score::Three => 4,
        Score::Four => 5,
        _ => 0,
    }
}
