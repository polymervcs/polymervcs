use common::auth::{loginsession::LoginSession, validation::serverurl::ServerUrl};
use dioxus::prelude::*;

#[component]
pub fn create_workspace(
    server_url: ServerUrl,
    login_session: LoginSession,
    on_create_workspace: Callback<(ServerUrl, String, String)>,
) -> Element {    
    let mut create_workspace_dir: Signal<Option<String>> = use_signal(|| None);
    let mut create_workspace_name: Signal<String> = use_signal(|| String::new());
    
    let onchange_select_dir = move |e: Event<FormData>| async move {
        let dir = e.data.files();
        let Some(dir) = dir.get(0) else { return; };
        let dir = dir.path();
        let Some(dir) = dir.to_str() else { return; };
        create_workspace_dir.set(Some(dir.into()));
    };

    let onchange_workspace_name = move |e: Event<FormData>| async move {
        create_workspace_name.set(e.value());
    };
    
    let onsubmit_selected = server_url.clone();
    let onsubmit = move |e: Event<FormData>| {
        // Dioxus form submission is inconsistent between web & desktop
        // Must call prevent_default() immediately and synchronously
        e.prevent_default();
        let selected = onsubmit_selected.clone();
        async move {
            let Some(create_workspace_dir) = create_workspace_dir.cloned() else { return; };
            let create_workspace_name = create_workspace_name.cloned();
            on_create_workspace.call((selected.clone(), create_workspace_dir, create_workspace_name));
        }
    };
    
    rsx! {
        form { onsubmit,
            div { class: "grid grid-cols-12 w-full max-w-full gap-6",
                label { class: "label col-span-3",
                    b { "Repository:" }
                }
                label { class: "label col-span-9", {server_url.server_url.to_string()} }

                label { class: "label col-span-3",
                    b { "Workspace Name" }
                }
                input {
                    r#type: "text",
                    onchange: onchange_workspace_name,
                    class: "label col-span-9",
                    placeholder: "Workspace Name",
                }

                label { class: "label col-span-3",
                    b { "Parent Directory:" }
                }
                input {
                    class: "label col-span-8",
                    readonly: true,
                    placeholder: "Choose Parent Directory",
                    value: create_workspace_dir.read().as_deref().unwrap_or(&""),
                }
                div { class: "col-span-1",
                    label {
                        r#for: "create-workspace-dir",
                        class: "btn btn-neutral",
                        "..."
                        input {
                            r#type: "file",
                            onchange: onchange_select_dir,
                            directory: true,
                            id: "create-workspace-dir",
                            hidden: true,
                        }
                    }
                }

                button { r#type: "submit", class: "btn btn-primary col-span-full", "Create Workspace" }
            }
        }
    }
}