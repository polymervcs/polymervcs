use common::{db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}};
use dioxus::{logger::tracing, prelude::*};


#[component]
pub fn signin(
    local_config_resource: Resource<LocalConfig>,
) -> Element {
    let Some(local_config) = local_config_resource.cloned() else { return rsx!{ }; };   

    let submit = move |e: Event<FormData>| {
        let mut local_config = local_config.clone();   
        async move {
            e.prevent_default();

            let values = e.data.values();
            let email = values.get("email").unwrap().as_value();
            let password = values.get("password").unwrap().as_value();

            let session = match common::client::signin::signin(&email, &password).await {
                Ok(session) => session,
                Err(err) => {
                    tracing::error!("{:?}", err);
                    return;
                },
            };

            // TODO: Cleanup
            let user_id = UserId::from(&session.user.id);
            local_config.sessions.insert(user_id, session);

            let selected = local_config.servers.get(&user_id)
                .map(|s| s.iter().take(1).next() )
                .unwrap_or(None);

            local_config.sign_in_state = Some(SignInState::SignedIn(user_id, selected.cloned()));
            let _ = local_config.write(&LocalConfig::path());
        }
    };

    rsx! {
        form { onsubmit: submit,
            div { class: "grid grid-cols-1 h-screen w-screen p-16 gap-4 place-content-center",
                input { r#type: "email", name: "email", class: "w-full input email", placeholder: "Email", required: true, }
                input { r#type: "password", name: "password", class: "w-full input password", placeholder: "Password", required: true }
                button { r#type: "submit", class: "btn btn-submit", "Submit", }
            }
        }
    }
}