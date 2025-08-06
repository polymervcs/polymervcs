use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}};
use dioxus::{logger::tracing, prelude::*};


#[component]
pub fn signin() -> Element {
    let submit = move |e: Event<FormData>| async move {
        e.stop_propagation();
        
        let email = e.data.values().get("email").unwrap().as_value();
        let password = e.data.values().get("password").unwrap().as_value();

        let session = match common::client::signin::signin(&email, &password).await {
            Ok(session) => session,
            Err(err) => {
                tracing::error!("{:?}", err);
                return;
            },
        };

        // TODO: Cleanup
        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
        let user_id = UserId::from(&session.user.id);
        local_config.sessions.insert(user_id, session); 
        local_config.sign_in_state = Some(SignInState::SignedIn(user_id, None));
        let _ = local_config.write(&LocalConfig::path());
    };

    rsx! {
        form { onsubmit: submit,
            div { class: "grid", class: "grid-cols-1", class: "h-screen", class: "w-screen", class: "p-16", class: "gap-4", class: "place-content-center",
                input { r#type: "email", class: "w-full", class: "input", name: "email", placeholder: "Email", required: true, }
                input { r#type: "password", class: "w-full", class: "input", name: "password", placeholder: "Password", required: true }
                button { r#type: "submit", class: "btn", "Submit", }
            }
        }
    }
}