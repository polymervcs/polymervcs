use common::{db::op::merge::{ConflictResolution, MergeFileType}, workspace::{activemerge::ActiveMerge, workspace::Workspace}};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::mergeitemgroup::MergeItemGroup, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn Merge(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
    from_branch_full_name: ReadSignal<Option<String>>,
    workspace_branch_full_name: ReadSignal<String>,
) -> Element {
    let (conflict_counts, conflict_files, clean_files) = match &*workspace.read().active_merge {
        Some(ActiveMerge::ResolvingMerge { conflicts, clean_files, .. }) => (
            Some((
                conflicts.iter().filter(|conflict| conflict.resolution.is_some()).count(),
                conflicts.len(),
            )),
            // Resolved conflicts only show up in the counter
            conflicts.iter().filter(|conflict| conflict.resolution.is_none()).map(|conflict| conflict.path.clone()).collect(),
            clean_files.0.clone(),
        ),
        Some(ActiveMerge::MergeReady { .. }) | None => (None, vec![], vec![]),
    };
    let all_conflicts_resolved = matches!(conflict_counts, Some((resolved_conflicts, total_conflicts)) if resolved_conflicts == total_conflicts);
    let conflicts_resolved_class = if all_conflicts_resolved { "text-success" } else { "" };

    let (mut changed_files, mut added_files, mut deleted_files) = (vec![], vec![], vec![]);
    for clean_file in clean_files {
        match clean_file.merge_file_type {
            MergeFileType::Changed { .. } => changed_files.push(clean_file.path),
            MergeFileType::Add { .. }     => added_files.push(clean_file.path),
            MergeFileType::Delete { .. }  => deleted_files.push(clean_file.path),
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
                group_name: "Conflicting items".to_string(),
                badge_class: "badge-error".to_string(),
                badge_letter: "!".to_string(),
                paths: conflict_files,
                render_item: move |path| rsx! {
                    ConflictContextMenu { send_workspace_msg, path, from_branch_full_name, workspace_branch_full_name }
                },
            },
            MergeItemGroup {
                group_name: "Changed items".to_string(),
                badge_class: "badge-info".to_string(),
                badge_letter: "C".to_string(),
                paths: changed_files,
            },
            MergeItemGroup {
                group_name: "Added items".to_string(),
                badge_class: "badge-primary".to_string(),
                badge_letter: "A".to_string(),
                paths: added_files,
            },
            MergeItemGroup {
                group_name: "Deleted items".to_string(),
                badge_class: "badge-error".to_string(),
                badge_letter: "D".to_string(),
                paths: deleted_files,
            },
        }
    }
}

#[component]
fn ConflictContextMenu(
    send_workspace_msg: SendWorkspaceMsg,
    path: String,
    from_branch_full_name: ReadSignal<Option<String>>,
    workspace_branch_full_name: ReadSignal<String>,
) -> Element {
    let keep_incoming_label = match &*from_branch_full_name.read() {
        Some(from_branch_full_name) => format!("Keep incoming changes ({from_branch_full_name})"),
        None => "Keep incoming changes".to_string(),
    };
    let keep_workspace_label = format!("Keep workspace changes ({})", workspace_branch_full_name.read());

    let resolve = |resolution: ConflictResolution| {
        let path = path.clone();
        move |_| send_workspace_msg.call(Message::ResolveConflict { path: path.clone(), resolution })
    };

    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                { path.clone() }
            }
            ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal",
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 0usize,
                    value: "".to_string(),
                    on_select: resolve(ConflictResolution::KeepIncoming),
                    { keep_incoming_label }
                },
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 1usize,
                    value: "".to_string(),
                    on_select: resolve(ConflictResolution::KeepWorkspace),
                    { keep_workspace_label }
                },
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 2usize,
                    value: "".to_string(),
                    on_select: move |_| send_workspace_msg.call(Message::MergeInExternalTool { path: path.clone() }),
                    "Merge in external tool"
                },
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
