use common::{db::op::merge::{ConflictKind, ConflictResolution, MergeFileType}, paths::RepoPath, workspace::{activemerge::ActiveMerge, workspace::Workspace}};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::{mergeitemgroup::MergeItemGroup, select::{Select, Selection, use_select_attributes, use_selection}}, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn Merge(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
    from_branch_full_name: ReadSignal<Option<String>>,
    workspace_branch_full_name: ReadSignal<String>,
) -> Element {
    let conflict_files = use_memo(move || match &*workspace.read().active_merge {
        Some(ActiveMerge::ResolvingMerge { conflicts, .. }) => conflicts.iter().filter(|conflict| conflict.resolution.is_none()).map(|conflict| conflict.path.clone()).collect(),
        Some(ActiveMerge::MergeReady { .. }) | None => vec![],
    });
    let selection = use_selection();

    let (conflict_counts, clean_files) = match &*workspace.read().active_merge {
        Some(ActiveMerge::ResolvingMerge { conflicts, clean_files, .. }) => (
            Some((
                conflicts.iter().filter(|conflict| conflict.resolution.is_some()).count(),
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
            Select::<RepoPath> { keys: conflict_files, selection,
                MergeItemGroup {
                    group_name: "Conflicting items".to_string(),
                    badge_class: "badge-error".to_string(),
                    badge_letter: "!".to_string(),
                    paths: conflict_files.cloned(),
                    render_item: move |path: RepoPath| {
                        let same_name_as = same_name_as(&workspace.read(), &path);
                        rsx! {
                            ConflictRow { send_workspace_msg, path, same_name_as, keys: conflict_files, selection, from_branch_full_name, workspace_branch_full_name }
                        }
                    },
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

// The workspace's path that a conflict's incoming path is the same name as on some systems, if that's the conflict
fn same_name_as(workspace: &Workspace, path: &RepoPath) -> Option<RepoPath> {
    let Some(ActiveMerge::ResolvingMerge { conflicts, .. }) = &*workspace.active_merge else { return None };
    match &conflicts.iter().find(|conflict| conflict.path == *path)?.kind {
        ConflictKind::SameName { workspace_path } => Some(workspace_path.clone()),
        ConflictKind::Contents => None,
    }
}

#[component]
fn ConflictRow(
    send_workspace_msg: SendWorkspaceMsg,
    path: RepoPath,
    // Only one of the two names can be kept, so there's nothing for a merge tool to merge
    same_name_as: Option<RepoPath>,
    keys: ReadSignal<Vec<RepoPath>>,
    selection: Signal<Selection<RepoPath>>,
    from_branch_full_name: ReadSignal<Option<String>>,
    workspace_branch_full_name: ReadSignal<String>,
) -> Element {
    let select_attributes = use_select_attributes(path.clone(), keys, selection);

    let selected_count = selection.read().selected_count();
    let count_label = if selected_count > 1 { format!(" on {selected_count} conflicts") } else { String::new() };
    let keep_incoming_label = match &*from_branch_full_name.read() {
        Some(from_branch_full_name) => format!("Keep incoming changes ({from_branch_full_name}){count_label}"),
        None => format!("Keep incoming changes{count_label}"),
    };
    let keep_workspace_label = format!("Keep workspace changes ({}){count_label}", workspace_branch_full_name.read());
    let merge_tool_label = format!("Merge in external tool{count_label}");

    let selected_paths = move || selection.read().selected_in_order(&keys.read());
    let resolve = |resolution: ConflictResolution| {
        move |_| send_workspace_msg.call(Message::ResolveConflicts { paths: selected_paths(), resolution })
    };

    rsx! {
        li { class: "list-row py-0.5 pl-13 aria-selected:bg-primary/25 aria-selected:rounded-none", ..select_attributes,
            div { class: "col-span-full",
                ContextMenu {
                    ContextMenuTrigger {
                        "{path}"
                        if let Some(same_name_as) = &same_name_as {
                            " (same name as {same_name_as})"
                        }
                    }
                    div { onclick: move |e| e.stop_propagation(),
                        ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal", z_index: "10",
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
                            if same_name_as.is_none() {
                                ContextMenuItem {
                                    class: "px-4 py-1 hover:bg-primary",
                                    index: 2usize,
                                    value: "".to_string(),
                                    on_select: move |_| send_workspace_msg.call(Message::MergeInExternalTool { paths: selected_paths() }),
                                    { merge_tool_label }
                                },
                            }
                        }
                    }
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
