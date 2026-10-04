use common::workspace::workspace::Workspace;
use dioxus::prelude::*;

use crate::views::workspace::{Message, SendWorkspaceMsg};

#[component]
pub fn Merge(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
    from_branch_full_name: ReadSignal<Option<String>>,
) -> Element {
    rsx! {
        div { class: "flex w-full items-center justify-between p-2 bg-base-200",
            span {
                if let Some(from_branch_full_name) = &*from_branch_full_name.read() {
                    "Merging from {from_branch_full_name}"
                }
            }
            button {
                class: "btn btn-sm btn-circle btn-neutral",
                r#type: "button",
                title: "Cancel merge",
                aria_label: "Cancel merge",
                onclick: move |_| send_workspace_msg.call(Message::CancelMerge),
                "x"
            }
        }
    }
}
