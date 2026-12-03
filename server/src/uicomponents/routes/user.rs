use dioxus::prelude::*;

use crate::{api::protected::users::get_own_profile, uicomponents::changepasswordform::ChangePasswordForm};

#[component]
pub fn User() -> Element {
    let mut profile_resource = use_resource(get_own_profile);

    let profile = match &*profile_resource.read() {
        None => return rsx! {
            div {
                class: "flex items-center justify-center p-8",
                span { class: "loading loading-xl loading-spinner text-primary" },
            }
        },
        Some(Err(err)) => return rsx! {
            div {
                class: "p-8",
                div {
                    class: "alert alert-error", role: "alert",
                    span { "{err}" },
                }
            }
        },
        Some(Ok(profile)) => profile.clone(),
    };

    let role = profile.role.as_ref().map(|role| role.name.clone()).unwrap_or_else(|| "None".to_string());
    let member_since = profile.user.confirmed_at.unwrap_or(profile.user.created_at).strftime("%Y-%m-%d").to_string();
    let last_signed_in = profile.user.last_sign_in_at
        .map(|at| at.strftime("%Y-%m-%d %H:%M UTC").to_string())
        .unwrap_or_else(|| "Never".to_string());
    let sessions = match profile.session_count {
        1 => "1 session".to_string(),
        count => format!("{count} sessions"),
    };

    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "{profile.user.email}"
                }
                div {
                    class: "overflow-x-auto",
                    table {
                        class: "table",
                        tbody {
                            tr {
                                th { "Email" }
                                td { "{profile.user.email}" }
                            }
                            tr {
                                th { "Role" }
                                td { "{role}" }
                            }
                            tr {
                                th { "Member since" }
                                td { "{member_since}" }
                            }
                            tr {
                                th { "Last signed in" }
                                td { "{last_signed_in}" }
                            }
                            tr {
                                th { "Signed in on" }
                                td { "{sessions}" }
                            }
                        }
                    }
                }
                div {
                    class: "card bg-base-200",
                    div {
                        class: "card-body",
                        h2 {
                            class: "card-title text-lg",
                            "Change password"
                        }
                        p {
                            class: "text-sm opacity-70",
                            "Changing your password signs you out everywhere else, including PolymerVCS clients."
                        }
                        ChangePasswordForm {
                            // Sessions and the last sign in both change
                            onchanged: move |_| profile_resource.restart(),
                        }
                    }
                }
            }
        }
    }
}
