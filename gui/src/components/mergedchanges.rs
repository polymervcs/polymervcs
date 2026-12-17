use std::collections::{HashMap, HashSet};

use common::{db::op::merge::ConflictResolution, paths::RepoPath, workspace::{activemerge::ActiveMerge, mergedfile::MergedFileType, workspace::Workspace}};
use dioxus::prelude::*;
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::{merge::MergeTitleRow, mergeitemgroup::MergeItemGroup, select::{Select, Selection, use_select_attributes, use_selection}}, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn MergedChanges(
    send_workspace_msg: SendWorkspaceMsg,
    workspace: ReadSignal<Workspace>,
    from_branch_full_name: ReadSignal<Option<String>>,
) -> Element {
    let is_resolving = matches!(&*workspace.read().active_merge, Some(ActiveMerge::ResolvingMerge { .. }));
    let is_empty = workspace.read().merged_files().is_empty();

    let mut changed_open = use_signal(|| true);
    let mut added_open = use_signal(|| true);
    let mut deleted_open = use_signal(|| true);

    // In the order the groups are shown. Closed groups don't show their rows, so shift-click ranges skip over them.
    let merged_paths = use_memo(move || {
        paths_by_group(&workspace.read())
            .into_iter()
            .zip([changed_open(), added_open(), deleted_open()])
            .filter(|(_, open)| *open)
            .flat_map(|(paths, _)| paths)
            .collect::<Vec<_>>()
    });
    let selection = use_selection();

    let mut resolutions = HashMap::new();
    let mut dir_paths = HashSet::new();
    for merged_file in workspace.read().merged_files() {
        if let Some(resolution) = merged_file.resolution {
            resolutions.insert(merged_file.path.clone(), resolution);
        }
        if merged_file.is_dir() {
            dir_paths.insert(merged_file.path.clone());
        }
    }
    let [changed_files, added_files, deleted_files] = paths_by_group(&workspace.read());

    let render_item = Callback::new(move |path: RepoPath| {
        let resolution = resolutions.get(&path).copied();
        let is_dir = dir_paths.contains(&path);
        rsx! {
            MergedItem { send_workspace_msg, path, is_dir, resolution, can_unresolve: is_resolving, keys: merged_paths, selection }
        }
    });

    rsx! {
        div { class: "border-2 border-base-300 rounded-lg overflow-hidden",
            MergeTitleRow { send_workspace_msg, from_branch_full_name, show_cancel: true }
            if is_empty {
                p { class: "text-xs opacity-70 p-2", "Conflicts show up here once they're resolved" }
            }
            div { class: "grid grid-cols-1 gap-2 p-2",
                // One selection across the groups, so a range can run from one group into the next
                Select::<RepoPath> { keys: merged_paths, selection,
                    MergeItemGroup {
                        group_name: "Merged changed items".to_string(),
                        badge_class: "badge-info".to_string(),
                        badge_letter: "C".to_string(),
                        paths: changed_files,
                        render_item,
                        default_open: changed_open(),
                        on_open_change: move |open: bool| changed_open.set(open),
                    },
                    MergeItemGroup {
                        group_name: "Merged added items".to_string(),
                        badge_class: "badge-primary".to_string(),
                        badge_letter: "A".to_string(),
                        paths: added_files,
                        render_item,
                        default_open: added_open(),
                        on_open_change: move |open: bool| added_open.set(open),
                    },
                    MergeItemGroup {
                        group_name: "Merged deleted items".to_string(),
                        badge_class: "badge-error".to_string(),
                        badge_letter: "D".to_string(),
                        paths: deleted_files,
                        render_item,
                        default_open: deleted_open(),
                        on_open_change: move |open: bool| deleted_open.set(open),
                    },
                }
            }
        }
    }
}

#[component]
fn MergedItem(
    send_workspace_msg: SendWorkspaceMsg,
    path: RepoPath,
    is_dir: bool,
    resolution: Option<ConflictResolution>,
    can_unresolve: bool,
    keys: ReadSignal<Vec<RepoPath>>,
    selection: Signal<Selection<RepoPath>>,
) -> Element {
    let select_attributes = use_select_attributes(path.clone(), keys, selection);

    let selected_count = selection.read().selected_count();
    let diff_label = if selected_count > 1 { format!("Diff {selected_count} items to workspace") } else { "Diff to workspace".to_string() };
    // Folders in a bigger selection are skipped when diffing
    let can_diff = selected_count > 1 || !is_dir;
    let diff_class = if can_diff {
        "px-4 py-1 hover:bg-primary"
    } else {
        "px-4 py-1 opacity-50 cursor-not-allowed"
    };
    // Undoing only acts on the row that was clicked, so it isn't offered for a bigger selection
    let can_unresolve = can_unresolve && resolution.is_some() && selected_count <= 1;

    rsx! {
        li { class: "list-row py-0.5 pl-13 aria-selected:bg-primary/25 aria-selected:rounded-none", ..select_attributes,
            div { class: "col-span-full",
                ContextMenu {
                    ContextMenuTrigger {
                        "{path}"
                        if let Some(resolution) = resolution {
                            span { class: "text-xs opacity-60 ml-2", { resolution_label(resolution) } }
                        }
                    }
                    // The menu sits inside the row, so clicking an item would also click the row and change the selection
                    div { onclick: move |e| e.stop_propagation(),
                        ContextMenuContent { class: "py-1 bg-base-200 rounded-sm border-1 font-normal", z_index: "10",
                            ContextMenuItem {
                                class: diff_class,
                                index: 0usize,
                                value: "".to_string(),
                                disabled: !can_diff,
                                on_select: move |_| send_workspace_msg.call(Message::DiffMergedInExternalTool { paths: selection.read().selected_in_order(&keys.read()) }),
                                { diff_label }
                            },
                            if can_unresolve {
                                ContextMenuItem {
                                    class: "px-4 py-1 hover:bg-primary",
                                    index: 1usize,
                                    value: "".to_string(),
                                    on_select: move |_| send_workspace_msg.call(Message::UnresolveConflict { path: path.clone() }),
                                    "Undo resolution"
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

// Changed, added and deleted, each sorted
fn paths_by_group(workspace: &Workspace) -> [Vec<RepoPath>; 3] {
    let (mut changed_files, mut added_files, mut deleted_files) = (vec![], vec![], vec![]);
    for merged_file in workspace.merged_files() {
        match merged_file.merged_file_type {
            MergedFileType::Changed { .. } => changed_files.push(merged_file.path.clone()),
            MergedFileType::Add { .. }     => added_files.push(merged_file.path.clone()),
            MergedFileType::Delete { .. }  => deleted_files.push(merged_file.path.clone()),
        }
    }
    let mut groups = [changed_files, added_files, deleted_files];
    for paths in &mut groups {
        paths.sort();
    }
    groups
}

fn resolution_label(resolution: ConflictResolution) -> &'static str {
    match resolution {
        ConflictResolution::KeepIncoming => "conflict, kept incoming",
        ConflictResolution::KeepWorkspace => "conflict, kept workspace",
        ConflictResolution::Merged => "conflict, merged",
    }
}
