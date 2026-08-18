use common::{auth::{loginsession::LoginSession, serversignin::ServerSignin}, localconfig::localconfig::{LocalConfig, SignInState}, pvcserror::PVCSError};
use commonui::components::{email::Email, password::Password};
use dioxus::prelude::*;
use validator::Validate;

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

    let server_url = use_signal(|| String::new());
    let email = use_signal(|| String::new());
    let password = use_signal(|| String::new());
    let server_signin = use_memo(move || ServerSignin {
        server_url: server_url.cloned(),
        email: email.cloned(),
        password: password.cloned(),
    });

    let validation = use_memo(move || { 
        (&*server_signin.read()).validate()
    });

    let submit = move |e: Event<FormData>| {
        let mut local_config = local_config.clone();   
        async move {
            e.prevent_default();

            component_state.set(ComponentState::SigningIn);
            debug!("Signing In");
            let sign_in_result = common::client::signin::signin(&*server_signin.read()).await;
            debug!("Signing In: Result");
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
            form { onsubmit: submit, class: "relative flex flex-col w-full m-auto px-16 gap-4 place-content-center",
                Email {
                    email,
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