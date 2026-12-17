use std::collections::{HashMap, HashSet};

use common::{client::lock::FileLock, db::user::UserId, localconfig::localconfig::*, paths::RepoPath, workspace::{manytomany::pendingfile::PendingFile, workspace::Workspace}};
use commonui::components::icons::arrowpath::ArrowPath;
use dioxus::{fullstack::Loader, prelude::*};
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
    file_locks: ReadSignal<HashMap<RepoPath, FileLock>>,
    mut lock_warnings: Signal<Vec<(Vec<RepoPath>, String)>>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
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
    let selection = use_selection::<RepoPath>();
    let selected_merged_paths = use_memo(move || {
        let workspace = workspace.read();
        let merged_paths = workspace.merged_files().iter()
            .filter(|merged_file| !merged_file.is_dir())
            .map(|merged_file| &merged_file.path)
            .collect::<HashSet<_>>();
        selection.read().selected_in_order(&pending_paths.read()).into_iter().filter(|path| merged_paths.contains(path)).collect::<Vec<_>>()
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
            if !lock_warnings.read().is_empty() {
                div { role: "alert", class: "alert alert-warning flex flex-col items-stretch gap-1",
                    div { class: "flex flex-row items-center",
                        span { class: "font-medium", "Some changed files couldn't be locked" }
                        button {
                            class: "btn btn-ghost btn-xs ml-auto",
                            onclick: move |_| lock_warnings.write().clear(),
                            "Dismiss"
                        }
                    }
                    ul { class: "text-sm",
                        for (paths, reason) in lock_warnings.read().iter().map(|(paths, reason)| (paths.iter().map(RepoPath::to_slash).collect::<Vec<_>>().join(", "), reason.clone())) {
                            li { key: "{paths}",
                                if reason.contains(paths.as_str()) { "{reason}" } else { "{paths}: {reason}" }
                            }
                        }
                    }
                }
            }
            textarea {
                class: "textarea textarea-info w-full border-primary border-2 rounded-lg",
                placeholder: "Comment",
                value: "{pending_comment}",
                oninput: move |e| { pending_comment.set(e.value()) },
            },
            // One selection across the groups, so a range can run from one group into the next
            Select::<RepoPath> { keys: pending_paths, selection,
                pending_item_group {
                    send_workspace_msg,
                    keys: pending_paths,
                    selection,
                    selected_merged_paths,
                    file_locks,
                    workspace,
                    user_emails_by_id,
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
                    file_locks,
                    workspace,
                    user_emails_by_id,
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
                    file_locks,
                    workspace,
                    user_emails_by_id,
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
                    file_locks,
                    workspace,
                    user_emails_by_id,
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
