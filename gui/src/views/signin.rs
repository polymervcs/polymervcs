use common::{auth::loginsession::LoginSession, localconfig::localconfig::{LocalConfig, SignInState}, pvcserror::PVCSError};
use commonui::components::{email::{Email, use_email_signal, use_email_validation}, password::{Password, use_password_signal}, serverurl::{ServerUrl, use_server_url_signal, use_server_url_validation}};
use dioxus::prelude::*;

#[derive(Debug)]
enum ComponentState {
    None,
    SigningIn,
    Result(Result<LoginSession, PVCSError>),
}

#[component]
pub fn signin(
    local_config_resource: Resource<LocalConfig>,
) -> Element {

    let local_config = local_config_resource
        .suspend()?
        .cloned();

    let mut component_state = use_signal(|| ComponentState::None);

    let server_url = use_server_url_signal();
    let email = use_email_signal();
    let password = use_password_signal();
    
    let server_url_validation = use_server_url_validation(server_url);
    let email_validation = use_email_validation(email);

    let onsubmit = move |e: Event<FormData>| {
        let mut local_config = local_config.clone();   
        async move {
            use common::{auth::wire::signin::Signin, client::signin::signin};
            e.prevent_default();
            if *&server_url_validation.read().is_err() { return ;} 
            if *&email_validation.read().is_err() { return ;} 

            component_state.set(ComponentState::SigningIn);

            let sign_in = Signin {
                email: email.cloned().email,
                password: password.cloned().password,
            };
            let sign_in_result = signin(&*server_url.read(), &sign_in).await;
            
            
            component_state.set(ComponentState::Result(sign_in_result));

            let ComponentState::Result(Ok(session)) = &*component_state.read() else { return; };
            let session = session.clone();

            // TODO: Cleanup
            let user_id = session.user.id.clone();
            local_config.sessions.insert(user_id.clone(), session);

            let selected = local_config.servers.get(&user_id)
                .map(|s| s.iter().take(1).next() )
                .unwrap_or(None);

            local_config.sign_in_state = Some(SignInState::SignedIn(user_id, selected.cloned()));
            let _ = local_config.write(&LocalConfig::path());
        }
    };

    let sign_in_state = &*component_state.read();

    rsx! {
        div { class: "flex h-screen w-screen",
            form {
                class: "relative flex flex-col w-full m-auto px-16 gap-4 place-content-center",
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
                    class: "btn btn-submit",
                    r#type: "submit",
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