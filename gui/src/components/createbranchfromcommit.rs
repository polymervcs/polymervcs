use common::{auth::validation::serverurl::ServerUrl, db::{branch::Branch, commit::Commit}};
use dioxus::prelude::*;

#[component]
pub fn CreateBranchFromCommit(
    server_url: ReadSignal<ServerUrl>,
    branch: ReadSignal<Branch>,
    commit: ReadSignal<Commit>,
    has_pending_changes: bool,
    on_confirm: Action<(ReadSignal<Commit>, String, bool), ()>,
) -> Element {
    let mut name = use_signal(String::new);
    let mut switch_to_branch = use_signal(|| true);

    rsx! {
        form {
            onsubmit: move |e| {
                e.prevent_default();
                on_confirm.call(commit, name.cloned(), *switch_to_branch.read() && !has_pending_changes);
            },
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
                    value: "{name.read()}",
                    oninput: move |e| { name.set(e.value()); },
                    class: "label col-span-9",
                    placeholder: "Branch Name",
                }

                label {
                    class: "label col-span-full gap-2",
                    title: if has_pending_changes { "Can't switch while the workspace has pending changes" } else { "" },
                    input {
                        r#type: "checkbox",
                        class: "checkbox checkbox-sm",
                        disabled: has_pending_changes,
                        checked: *switch_to_branch.read() && !has_pending_changes,
                        onchange: move |e| { switch_to_branch.set(e.checked()); },
                    }
                    "Switch to new branch"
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