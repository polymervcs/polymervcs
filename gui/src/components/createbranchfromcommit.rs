use common::{auth::validation::serverurl::ServerUrl, db::{branch::Branch, commit::Commit}};
use dioxus::prelude::*;

#[component]
pub fn CreateBranchFromCommit(
    server_url: ReadSignal<ServerUrl>,
    operation: ReadSignal<String>,
    branch: ReadSignal<Branch>,
    commit: ReadSignal<Commit>,
    mut name: Signal<String>,
    on_confirm: Action<(ReadSignal<String>, ReadSignal<Commit>, Signal<String>), ()>,
) -> Element {    
    rsx! {
        form { 
            onsubmit: move |_| on_confirm.call(operation, commit, name),
            div {
                class: "grid grid-cols-12 w-full max-w-full gap-6",
                label {
                    class: "label col-span-3",
                    b {
                        "Repository:" 
                    }
                },
                label {
                    class: "label col-span-9", {(&*server_url.read()).server_url.to_string()}
                },
                label {
                    class: "label col-span-3",
                    b {
                        "Parent Branch:"
                    }
                },
                label {
                    class: "label col-span-9", { (&*branch.read()).name.clone() }
                },

                label {
                    class: "label col-span-3",
                    b {
                        "Parent Commit:"
                    },
                },
                label {
                    class: "label col-span-9",
                    { (&*commit.read()).message.to_string() }
                },

                label {
                    class: "label col-span-3",
                    b {
                        "Branch Name"
                    }
                }
                input {
                    r#type: "text",
                    onchange: move |e| { name.set(e.value()); },
                    class: "label col-span-9",
                    placeholder: "Branch Name",
                }

                button {
                    class: "btn btn-primary col-span-full", 
                    r#type: "submit",
                    "Create Branch"
                }
            }
        }
    }
}