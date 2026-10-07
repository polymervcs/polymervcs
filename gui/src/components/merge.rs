use common::workspace::{activemerge::ActiveMerge, workspace::Workspace};
use dioxus::prelude::*;

use crate::views::workspace::{Message, SendWorkspaceMsg};

#[component]
pub fn Merge(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
    from_branch_full_name: ReadSignal<Option<String>>,
) -> Element {
    let conflict_counts = match &*workspace.read().active_merge {
        Some(ActiveMerge::ResolvingMerge { conflicts, .. }) => Some((
            conflicts.iter().filter(|conflict| conflict.resolved).count(),
            conflicts.len(),
        )),
        Some(ActiveMerge::MergeReady { .. }) | None => None,
    };
    let all_conflicts_resolved = matches!(conflict_counts, Some((resolved_conflicts, total_conflicts)) if resolved_conflicts == total_conflicts);
    let conflicts_resolved_class = if all_conflicts_resolved { "text-success" } else { "" };

    rsx! {
        MergeTitleRow { send_workspace_msg, from_branch_full_name, show_cancel: true }
        if let Some((resolved_conflicts, total_conflicts)) = conflict_counts {
            div { class: "flex w-full items-center gap-2 p-2",
                if all_conflicts_resolved {
                    button {
                        class: "btn btn-sm btn-primary",
                        r#type: "button",
                        onclick: move |_| send_workspace_msg.call(Message::ApplyMerge),
                        "Apply Merge"
                    }
                }
                span {
                    span { class: conflicts_resolved_class, "{resolved_conflicts}/{total_conflicts}" }
                    " conflicts resolved"
                }
            }
        }
    }
}

#[component]
pub fn MergeTitleRow(
    send_workspace_msg: SendWorkspaceMsg,
    from_branch_full_name: ReadSignal<Option<String>>,
    show_cancel: bool,
) -> Element {
    rsx! {
        div { class: "flex w-full items-center justify-between p-2 bg-base-200",
            span {
                if let Some(from_branch_full_name) = &*from_branch_full_name.read() {
                    "Merging from {from_branch_full_name}"
                }
            }
            if show_cancel {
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
}
