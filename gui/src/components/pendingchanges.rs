use std::collections::HashSet;

use common::{localconfig::localconfig::*, workspace::{manytomany::pendingfile::PendingFile, workspace::Workspace}};
use commonui::components::icons::arrowpath::ArrowPath;
use dioxus::prelude::*;
use serde::{Deserialize, Serialize};

use crate::{components::{mergedchanges::MergedChanges, pendingitemgroup::pending_item_group, select::{Select, use_selection}}, views::workspace::{Message, SendWorkspaceMsg}};

#[derive(Debug, Serialize, Deserialize, PartialEq, Clone, Store, Default)]
pub(crate) struct PendingFilesResult {
    pub all_files: Vec<PendingFile>,
    pub added_files: Vec<PendingFile>,
    pub deleted_files: Vec<PendingFile>,
    pub changed_files: Vec<PendingFile>,
    pub renamed_files: Vec<PendingFile>,
}

#[component]
pub fn PendingChanges(
    send_workspace_msg: SendWorkspaceMsg,
    // WriteStore (not ReadStore) so the field projections below can convert into ReadStore<Vec<PendingFile>>;
    // dioxus-stores only implements that conversion for writable lenses.
    pending_changes: WriteStore<PendingFilesResult>,
    workspace_view: Store<WorkspaceViewState>,
    workspace: ReadSignal<Workspace>,
    merge_from_branch_full_name: ReadSignal<Option<String>>,
) -> Element {
    let mut pending_comment = use_signal(|| String::new());

    info!("pending_changes.added_files().len() {:?}", pending_changes.added_files().read().len());

    // In the order the groups are shown. Closed groups don't show their rows, so shift-click ranges skip over them.
    // A memo, so every row shares the one list rather than each being passed its own copy.
    let pending_paths = use_memo(move || {
        let pending_changes = pending_changes.read();
        [
            (&pending_changes.changed_files, workspace_view.changed_items_expanded().cloned()),
            (&pending_changes.added_files, workspace_view.added_items_expanded().cloned()),
            (&pending_changes.deleted_files, workspace_view.deleted_items_expanded().cloned()),
            (&pending_changes.renamed_files, workspace_view.renamed_items_expanded().cloned()),
        ]
            .into_iter()
            .filter(|(_, expanded)| *expanded)
            .flat_map(|(pending_files, _)| pending_files.iter().map(|pending_file| pending_file.path.clone()))
            .collect::<Vec<_>>()
    });
    let selection = use_selection::<String>();
    let selected_merged_paths = use_memo(move || {
        let workspace = workspace.read();
        let merged_paths = workspace.merged_files().iter()
            .filter(|merged_file| !merged_file.is_dir)
            .map(|merged_file| merged_file.path.as_str())
            .collect::<HashSet<_>>();
        selection.read().selected_in_order(&pending_paths.read()).into_iter().filter(|path| merged_paths.contains(path.as_str())).collect::<Vec<_>>()
    });

    rsx! {
        div { class: "grid grid-cols-1 gap-2",
            div { class: "flex w-full max-w-full gap-1 py-1 border-y-2 border-base-200",
                button {
                    class: "btn btn-square",
                    title: "Refresh",
                    aria_label: "Refresh",
                    onclick: move |_| { send_workspace_msg.call(Message::Refresh) },
                    ArrowPath { class: "h-[1.25em]" }
                },
                button {
                    class: "btn btn-primary",
                    onclick: move |_| { send_workspace_msg.call(Message::Commit { message: pending_comment }) },
                    "Commit"
                },
                button {
                    class: "btn btn-error ml-auto",
                    onclick: move |_|  { send_workspace_msg.call(Message::Undo) },
                    "Undo"
                },
            },
            textarea {
                class: "textarea textarea-info w-full border-primary border-2 rounded-lg",
                placeholder: "Comment",
                value: "{pending_comment}",
                oninput: move |e| { pending_comment.set(e.value()) },
            },
            // One selection across the groups, so a range can run from one group into the next
            Select::<String> { keys: pending_paths, selection,
                pending_item_group {
                    send_workspace_msg,
                    keys: pending_paths,
                    selection,
                    selected_merged_paths,
                    group_name: "Changed items".to_string(),
                    badge_class: "badge-info".to_string(),
                    badge_letter: "C".to_string(),
                    pending_items: pending_changes.changed_files(),
                    default_open: workspace_view.changed_items_expanded().cloned(),
                    on_open_change: move |open: bool| { workspace_view.changed_items_expanded().set(open) },
                },
                pending_item_group {
                    send_workspace_msg,
                    keys: pending_paths,
                    selection,
                    selected_merged_paths,
                    group_name: "Added items".to_string(),
                    badge_class: "badge-primary".to_string(),
                    badge_letter: "A".to_string(),
                    pending_items: pending_changes.added_files(),
                    default_open: workspace_view.added_items_expanded().cloned(),
                    on_open_change: move |open: bool| { workspace_view.added_items_expanded().set(open) },
                },
                pending_item_group {
                    send_workspace_msg,
                    keys: pending_paths,
                    selection,
                    selected_merged_paths,
                    group_name: "Deleted items".to_string(),
                    badge_class: "badge-error".to_string(),
                    badge_letter: "D".to_string(),
                    pending_items: pending_changes.deleted_files(),
                    default_open: workspace_view.deleted_items_expanded().cloned(),
                    on_open_change: move |open: bool| { workspace_view.deleted_items_expanded().set(open) },
                },
                pending_item_group {
                    send_workspace_msg,
                    keys: pending_paths,
                    selection,
                    selected_merged_paths,
                    group_name: "Renamed items".to_string(),
                    badge_class: "badge-secondary".to_string(),
                    badge_letter: "R".to_string(),
                    pending_items: pending_changes.renamed_files(),
                    default_open: workspace_view.renamed_items_expanded().cloned(),
                    on_open_change: move |open: bool| { workspace_view.renamed_items_expanded().set(open) },
                }
            }
            if workspace.read().active_merge.is_some() {
                MergedChanges { send_workspace_msg, workspace, from_branch_full_name: merge_from_branch_full_name }
            }
        }
    }
}
