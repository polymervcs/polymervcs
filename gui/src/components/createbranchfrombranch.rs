use common::{auth::validation::serverurl::ServerUrl, db::branch::Branch};
use dioxus::prelude::*;

#[component]
pub fn CreateBranchFromBranch(
    server_url: ReadSignal<ServerUrl>,
    operation: ReadSignal<String>,
    branch: ReadSignal<Branch>,
    mut name: Signal<String>,
    on_confirm: Action<(ReadSignal<String>, ReadSignal<Branch>, Signal<String>), ()>,
) -> Element {    
    rsx! {
        form { 
            onsubmit: move |_| on_confirm.call(operation, branch, name),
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