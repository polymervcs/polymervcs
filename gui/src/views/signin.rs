use common::{auth::loginsession::LoginSession, db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}, pvcserror::PVCSError};
use dioxus::{logger::tracing, prelude::*};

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

    let submit = move |e: Event<FormData>| {
        let mut local_config = local_config.clone();   
        async move {
            e.prevent_default();

            let FormValue::Text(email) = e.data.get_first(&"email").unwrap() else { return; };
            let FormValue::Text(password) = e.data.get_first(&"password").unwrap() else { return; };

            component_state.set(ComponentState::SigningIn);
            tracing::debug!("Signing In");
            let sign_in_result = common::client::signin::signin(&email, &password).await;
            tracing::debug!("Signing In: Result");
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
                input { r#type: "email", name: "email", class: "w-full input email", placeholder: "Email", required: true, }
                input { r#type: "password", name: "password", class: "w-full input password", placeholder: "Password", required: true }
                button { r#type: "submit", class: "btn btn-submit", "Submit", },
                if let ComponentState::SigningIn = sign_in_state {
                    div {
                        class: "absolute flex overflow-x-auto items-center justify-center left-16 right-16 -bottom-12",
                        span { class: "loading loading-xl loading-spinner text-primary" },
                    },
                }
                if let ComponentState::Result(Err(_)) = sign_in_state {
                    div {
                        class: "absolute alert alert-error left-16 right-16 -bottom-16", role: "alert",
                        span { "Sign in Failed. Please check your username and password." },
                    },
                }
            }
        }        
    }
}