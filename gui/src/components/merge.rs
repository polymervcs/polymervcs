use common::workspace::workspace::Workspace;
use dioxus::prelude::*;

use crate::views::workspace::SendWorkspaceMsg;

#[component]
pub fn Merge(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
) -> Element {
    rsx! {}
}
