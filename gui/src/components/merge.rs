use common::{db::op::merge::MergeFileType, workspace::{activemerge::ActiveMerge, workspace::Workspace}};
use dioxus::prelude::*;

use crate::{components::mergeitemgroup::MergeItemGroup, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn Merge(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
    from_branch_full_name: ReadSignal<Option<String>>,
) -> Element {
    let (conflict_counts, clean_files) = match &*workspace.read().active_merge {
        Some(ActiveMerge::ResolvingMerge { conflicts, clean_files, .. }) => (
            Some((
                conflicts.iter().filter(|conflict| conflict.resolved).count(),
                conflicts.len(),
            )),
            clean_files.0.clone(),
        ),
        Some(ActiveMerge::MergeReady { .. }) | None => (None, vec![]),
    };
    let all_conflicts_resolved = matches!(conflict_counts, Some((resolved_conflicts, total_conflicts)) if resolved_conflicts == total_conflicts);
    let conflicts_resolved_class = if all_conflicts_resolved { "text-success" } else { "" };

    let (mut changed_files, mut added_files, mut deleted_files) = (vec![], vec![], vec![]);
    for clean_file in clean_files {
        match clean_file.merge_file_type {
            MergeFileType::Changed { .. } => changed_files.push(clean_file),
            MergeFileType::Add { .. }     => added_files.push(clean_file),
            MergeFileType::Delete { .. }  => deleted_files.push(clean_file),
        }
    }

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
        div { class: "grid grid-cols-1 gap-2 p-2",
            MergeItemGroup {
                group_name: "Changed items".to_string(),
                badge_class: "badge-info".to_string(),
                badge_letter: "C".to_string(),
                merge_items: changed_files,
            },
            MergeItemGroup {
                group_name: "Added items".to_string(),
                badge_class: "badge-primary".to_string(),
                badge_letter: "A".to_string(),
                merge_items: added_files,
            },
            MergeItemGroup {
                group_name: "Deleted items".to_string(),
                badge_class: "badge-error".to_string(),
                badge_letter: "D".to_string(),
                merge_items: deleted_files,
            },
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
