use common::{localconfig::localconfig::*, workspace::{manytomany::pendingfile::{PendingFileType, PendingFile}, op::pending::get_pending_files}};
use dioxus::prelude::*;

use crate::{components::pendingitemgroup::pending_item_group, views::workspace::Message};

#[derive(Debug, Clone, Store, Default)]
struct PendingFilesResult {
    all_files: Vec<PendingFile>,
    added_files: Vec<PendingFile>,
    deleted_files: Vec<PendingFile>,
    changed_files: Vec<PendingFile>,
    renamed_files: Vec<PendingFile>,
}

#[component]
pub fn pending_changes(
    send_workspace_msg: Action<(Message,), ()>,
    workspace_view: Store<WorkspaceViewState>,
) -> Element {
    let mut pending_comment = use_signal(|| String::new());

    let pending_changes = use_resource(move || {
        async move {
            let pending_files = match get_pending_files(&*workspace_view.workspace_dir().read()).await {
                Ok(pending) => pending,
                Err(err) => {
                    debug!("Error getting pending files: {:?}", err);
                    vec![]
                }
            };

            let mut result = PendingFilesResult::default();
            for pending_file in pending_files {
                match pending_file.pending_file_type {
                    PendingFileType::Add        => result.added_files.push(pending_file.clone()),
                    PendingFileType::Delete { .. }  => result.deleted_files.push(pending_file.clone()),
                    PendingFileType::Changed { .. } => result.changed_files.push(pending_file.clone()),
                    PendingFileType::Renamed { .. } => result.renamed_files.push(pending_file.clone()),
                    PendingFileType::RenamedAndChanged { .. } => {},
                }
                result.all_files.push(pending_file);
            }

            result
        }
    }).suspend()?;
    let pending_changes = use_store(|| pending_changes.cloned());

    rsx! {
        div { class: "grid grid-cols-1 gap-2",
            div { class: "grid grid-cols-12 w-full max-w-full gap-1",
                button {
                    class: "btn col-span-2",
                    onclick: move |_| { send_workspace_msg.call(Message::Refresh) },
                    "Refresh"
                },
                button {
                    class: "btn btn-primary col-span-2", 
                    onclick: move |_| { send_workspace_msg.call(Message::Commit) },
                    "Commit"
                },
                button {
                    class: "btn btn-error col-span-2 col-start-11",
                    onclick: move |_|  { send_workspace_msg.call(Message::Undo) },
                    "Undo"
                },
            },
            textarea {
                class: "textarea textarea-info w-full border-primary border-2 rounded-lg",
                placeholder: "Comment",
                oninput: move |e| { pending_comment.set(e.value()) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Changed items".to_string(),
                badge_class: "badge-info".to_string(),
                badge_letter: "C".to_string(),
                pending_items: pending_changes.changed_files(),
                default_open: workspace_view.changed_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.changed_items_expanded().set(open) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Added items".to_string(),
                badge_class: "badge-primary".to_string(),
                badge_letter: "A".to_string(),
                pending_items: pending_changes.added_files(),
                default_open: workspace_view.added_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.added_items_expanded().set(open) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Deleted items".to_string(),
                badge_class: "badge-error".to_string(),
                badge_letter: "D".to_string(),
                pending_items: pending_changes.deleted_files(),
                default_open: workspace_view.deleted_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.deleted_items_expanded().set(open) },
            },
            pending_item_group {
                send_workspace_msg,
                group_name: "Renamed items".to_string(),
                badge_class: "badge-secondary".to_string(),
                badge_letter: "R".to_string(),
                pending_items: pending_changes.renamed_files(),
                default_open: workspace_view.renamed_items_expanded().cloned(),
                on_open_change: move |open: bool| { workspace_view.renamed_items_expanded().set(open) },
            }
        }
    }
}
