use std::path::PathBuf;

use common::{auth::{loginsession::LoginSession, validation::serverurl::ServerUrl}, db::{branch::Branch, commit::Commit, user::UserId}};
use dioxus::prelude::*;

use crate::views::workspace;

#[component]
pub fn create_branch(
    workspace_state: Signal<workspace::ComponentState>,
    server_url: ServerUrl,
    login_session: LoginSession,
    workspace_dir: ReadStore<PathBuf>,
    parent_branch: Branch,
    parent_commit: Option<Commit>,
    on_create_branch: Callback<(ServerUrl, String, Branch, Option<Commit>)>,
) -> Element {    
    let mut create_branch_name: Signal<String> = use_signal(|| String::new());
    
    let onsubmit_selected = server_url.clone();
    let onsubmit_parent_branch = parent_branch.clone();
    let onsubmit_parent_commit = parent_commit.clone();
    let onsubmit = move |e: Event<FormData>| {
        // Dioxus form submission is inconsistent between web & desktop
        // Must call prevent_default() immediately and synchronously
        e.prevent_default();
        let selected = onsubmit_selected.clone();
        let parent_branch = onsubmit_parent_branch.clone();
        let parent_commit_name = onsubmit_parent_commit.clone();
        spawn(async move {
            on_create_branch.call((selected, create_branch_name.cloned(), parent_branch, parent_commit_name));
        });
    };
    
    rsx! {
        form { onsubmit,
            div { class: "grid grid-cols-12 w-full max-w-full gap-6",
                label { class: "label col-span-3",
                    b { "Repository:" }
                }
                label { class: "label col-span-9", {server_url.server_url.to_string()} }

                label { class: "label col-span-3",
                    b { "Parent Branch:" }
                }
                label { class: "label col-span-9", {parent_branch.name} }

                if let Some(parent_commit) = parent_commit {
                    label { class: "label col-span-3",
                        b { "Parent Commit:" }
                    }
                    label { class: "label col-span-9", {parent_commit.message} }
                }

                label { class: "label col-span-3",
                    b { "Branch Name" }
                }
                input {
                    r#type: "text",
                    onchange: { move |e| {
                        create_branch_name.set(e.value());
                    }},
                    class: "label col-span-9",
                    placeholder: "Branch Name",
                }

                button { r#type: "submit", class: "btn btn-primary col-span-full", "Create Branch" }
                if let workspace::ComponentState::CreatingBranch = &*workspace_state.read() {
                    div { class: "absolute flex overflow-x-auto items-center justify-center left-16 right-16 -bottom-12",
                        span { class: "loading loading-xl loading-spinner text-primary" }
                    }
                }
            }
        }
    }
}