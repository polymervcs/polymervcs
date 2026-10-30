use std::collections::HashMap;

use common::{db::op::merge::ConflictResolution, workspace::{activemerge::ActiveMerge, mergedfile::MergedFileType, workspace::Workspace}};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::{merge::MergeTitleRow, mergeitemgroup::MergeItemGroup}, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn MergedChanges(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
    from_branch_full_name: ReadSignal<Option<String>>,
) -> Element {
    let is_resolving = matches!(&*workspace.read().active_merge, Some(ActiveMerge::ResolvingMerge { .. }));

    let mut resolutions = HashMap::new();
    let (mut changed_files, mut added_files, mut deleted_files) = (vec![], vec![], vec![]);
    for merged_file in workspace.read().merged_files() {
        if let Some(resolution) = merged_file.resolution {
            resolutions.insert(merged_file.path.clone(), resolution);
        }
        match merged_file.merged_file_type {
            MergedFileType::Changed { .. } => changed_files.push(merged_file.path.clone()),
            MergedFileType::Add { .. }     => added_files.push(merged_file.path.clone()),
            MergedFileType::Delete { .. }  => deleted_files.push(merged_file.path.clone()),
        }
    }
    let is_empty = resolutions.is_empty() && changed_files.is_empty() && added_files.is_empty() && deleted_files.is_empty();
    for paths in [&mut changed_files, &mut added_files, &mut deleted_files] {
        paths.sort();
    }

    let render_item = Callback::new(move |path: String| {
        let resolution = resolutions.get(&path).copied();
        rsx! {
            li { class: "list-row py-0.5 pl-13",
                MergedItem { send_workspace_msg, path, resolution, can_unresolve: is_resolving }
            }
        }
    });

    rsx! {
        div { class: "border-2 border-base-300 rounded-lg overflow-hidden",
            MergeTitleRow { send_workspace_msg, from_branch_full_name, show_cancel: true }
            if is_empty {
                p { class: "text-xs opacity-70 p-2", "Conflicts show up here once they're resolved" }
            }
            div { class: "grid grid-cols-1 gap-2 p-2",
                MergeItemGroup {
                    group_name: "Merged changed items".to_string(),
                    badge_class: "badge-info".to_string(),
                    badge_letter: "C".to_string(),
                    paths: changed_files,
                    render_item,
                },
                MergeItemGroup {
                    group_name: "Merged added items".to_string(),
                    badge_class: "badge-primary".to_string(),
                    badge_letter: "A".to_string(),
                    paths: added_files,
                    render_item,
                },
                MergeItemGroup {
                    group_name: "Merged deleted items".to_string(),
                    badge_class: "badge-error".to_string(),
                    badge_letter: "D".to_string(),
                    paths: deleted_files,
                    render_item,
                },
            }
        }
    }
}

#[component]
fn MergedItem(
    send_workspace_msg: SendWorkspaceMsg,
    path: String,
    resolution: Option<ConflictResolution>,
    can_unresolve: bool,
) -> Element {
    let label = rsx! {
        { path.clone() }
        if let Some(resolution) = resolution {
            span { class: "text-xs opacity-60 ml-2", { resolution_label(resolution) } }
        }
    };
    if !can_unresolve || resolution.is_none() { return label; }

    rsx! {
        ContextMenu {
            ContextMenuTrigger {
                { label }
            }
            ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal",
                ContextMenuItem {
                    class: "px-4 py-1 hover:bg-primary",
                    index: 0usize,
                    value: "".to_string(),
                    on_select: move |_| send_workspace_msg.call(Message::UnresolveConflict { path: path.clone() }),
                    "Undo resolution"
                },
            }
        }
    }
}

fn resolution_label(resolution: ConflictResolution) -> &'static str {
    match resolution {
        ConflictResolution::KeepIncoming => "conflict, kept incoming",
        ConflictResolution::KeepWorkspace => "conflict, kept workspace",
        ConflictResolution::Merged => "conflict, merged",
    }
}
