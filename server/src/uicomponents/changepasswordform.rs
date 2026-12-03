use dioxus::prelude::*;

use commonui::components::{newpassword::{NewPassword, use_new_password_signal, use_new_password_validation, use_new_password_visible_signal}, password::{Password, use_password_signal, use_password_validation, use_password_visible_signal}};
use common::auth::validation::password::Password as AuthPassword;

use crate::{api::protected::changepassword::post_change_password, uicomponents::{hooks::uselocalstorageloginsession::{set_bearer_headers, use_local_storage_login_session}, resetform::reset_form}};

const CHANGE_PASSWORD_FORM_ID: &str = "change-password-form";

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Changing,
    Changed,
    Failed(String),
}

#[component]
pub fn ChangePasswordForm(onchanged: EventHandler<()>) -> Element {
    let mut local_storage_login_session = use_local_storage_login_session();

    let mut component_state = use_signal(|| ComponentState::None);

    let mut current_password = use_password_signal();
    let mut current_password_visible = use_password_visible_signal();
    let current_password_validation = use_password_validation(current_password);

    let mut new_password = use_new_password_signal();
    let mut new_password_visible = use_new_password_visible_signal();
    let new_password_validation = use_new_password_validation(new_password);

    let has_any_validation_errors = use_memo(move || {
        (&*current_password_validation.read()).is_err()
        || (&*new_password_validation.read()).is_err()
    });

    let onsubmit = move |e: Event<FormData>| async move {
        e.prevent_default();
        current_password_visible.set(false);
        new_password_visible.set(false);

        if *has_any_validation_errors.read() { return; }

        component_state.set(ComponentState::Changing);

        match post_change_password(current_password.cloned().password, new_password.cloned().password).await {
            Ok(login_session) => {
                info!("Password changed, using the new session");
                // Every other session was ended, including the one this page was using.
                // Switch the headers now, rather than when storage next renders, so onchanged can reload with them.
                set_bearer_headers(Some(login_session.clone()));
                local_storage_login_session.set(Some(login_session));
                current_password.set(AuthPassword { password: String::new() });
                new_password.set(AuthPassword { password: String::new() });
                reset_form(CHANGE_PASSWORD_FORM_ID);
                component_state.set(ComponentState::Changed);
                onchanged.call(());
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    rsx! {
        form {
            id: CHANGE_PASSWORD_FORM_ID,
            class: "flex flex-col w-full gap-4 fieldset",
            onsubmit: onsubmit,
            Password {
                password: current_password,
                password_visible: current_password_visible,
                placeholder: "Current password",
            },
            NewPassword {
                new_password,
                new_password_validation,
                new_password_visible,
                placeholder: "New password",
            },
            button {
                class: "btn btn-submit self-start",
                r#type: "submit",
                disabled: *has_any_validation_errors.read() || *component_state.read() == ComponentState::Changing,
                "Change password"
            }
            match &*component_state.read() {
                ComponentState::None => rsx! { },
                ComponentState::Changing => rsx! {
                    div {
                        class: "flex items-center justify-center",
                        span { class: "loading loading-xl loading-spinner text-primary" },
                    }
                },
                ComponentState::Changed => rsx! {
                    div {
                        class: "alert alert-success", role: "alert",
                        span { "Your password has been changed, and you have been signed out everywhere else." },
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
