use std::collections::HashMap;

use common::{client::{diff::DiffBase, lock::FileLock}, db::{lock::LockType, user::UserId}, paths::RepoPath, workspace::{manytomany::pendingfile::PendingFile, workspace::Workspace}};
use commonui::components::icons::lockclosed::LockClosed;
use dioxus::{fullstack::Loader, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};

use crate::{components::select::{Selection, use_select_attributes}, views::workspace::Message};

#[component]
pub fn PendingItem(
    send_workspace_msg: Action<(Message,), ()>,
    pending_item: ReadSignal<PendingFile>,
    keys: ReadSignal<Vec<RepoPath>>,
    selection: Signal<Selection<RepoPath>>,
    selected_merged_paths: ReadSignal<Vec<RepoPath>>,
    file_locks: ReadSignal<HashMap<RepoPath, FileLock>>,
    workspace: ReadSignal<Workspace>,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    // The row itself is rendered here rather than by the group, so it can be made selectable
    let select_attributes = use_select_attributes((&*pending_item.read()).path.clone(), keys, selection);

    let selected_count = selection.read().selected_count();
    let diff_label = if selected_count > 1 { format!("Diff {selected_count} items to workspace") } else { "Diff to workspace".to_string() };
    // Folders in a bigger selection are skipped when diffing
    let can_diff = selected_count > 1 || !(&*pending_item.read()).is_dir;
    let diff_class = if can_diff {
        "px-4 py-1 hover:bg-primary"
    } else {
        "px-4 py-1 opacity-50 cursor-not-allowed"
    };
    let merged_count = selected_merged_paths.read().len();
    let merge_resolution_label = if merged_count > 1 { format!("Diff {merged_count} items to merge resolution") } else { "Diff to merge resolution".to_string() };

    // Like diffing, locking acts on the whole selection, leaving out what doesn't need it
    let mut to_lock = vec![];
    let mut to_release = vec![];
    for path in selection.read().selected_in_order(&keys.read()) {
        match file_locks.read().get(&path) {
            Some(file_lock) if file_lock.is_locked_by(&workspace.read()) => to_release.push(path),
            Some(_) => to_lock.push(path),
            None => {},
        }
    }
    let lock_label = if to_lock.len() > 1 { format!("Lock {} items", to_lock.len()) } else { "Lock".to_string() };
    let release_label = if to_release.len() > 1 { format!("Release {} locks", to_release.len()) } else { "Release lock".to_string() };
    let lock_index = 1 + (merged_count > 0) as usize;
    let release_index = lock_index + (!to_lock.is_empty()) as usize;

    let lock_badge = file_locks.read().get(&(&*pending_item.read()).path)
        .map(|file_lock| LockBadge::new(file_lock, &workspace.read(), &user_emails_by_id.read()));

    rsx! {
        li { class: "list-row py-0.5 pl-13 aria-selected:bg-primary/25 aria-selected:rounded-none", ..select_attributes,
            div { class: "col-span-full",
                ContextMenu {
                    ContextMenuTrigger {
                        div { class: "flex flex-row gap-2 items-center",
                            input {
                                r#type: "checkbox",
                                // Don't let the browser toggle the box; `checked` follows the store once the update is saved,
                                // so a failed update can't leave the box out of sync.
                                // Stopping propagation also keeps the click from changing the row selection.
                                onclick: move |e| {
                                    e.stop_propagation();
                                    e.prevent_default();
                                    send_workspace_msg.call(Message::UpdatePendingFileToBeCommitted { pending_file: pending_item, to_be_committed: !(&*pending_item.read()).to_be_committed });
                                },
                                class: "checkbox checkbox-sm",
                                checked: (&*pending_item.read()).to_be_committed,
                            },
                            { (&*pending_item.read()).path.to_string() }
                            if let Some(LockBadge { class, label, title, is_locked }) = lock_badge {
                                div { class: "badge badge-xs gap-1 {class}", title: "{title}",
                                    if is_locked {
                                        LockClosed { class: "h-[1em]" }
                                    }
                                    "{label}"
                                }
                            }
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
                                on_select: move |_| send_workspace_msg.call(Message::DiffInExternalTool { paths: selection.read().selected_in_order(&keys.read()), base: DiffBase::Committed }),
                                { diff_label }
                            },
                            if merged_count > 0 {
                                ContextMenuItem {
                                    class: "px-4 py-1 hover:bg-primary",
                                    index: 1usize,
                                    value: "".to_string(),
                                    on_select: move |_| send_workspace_msg.call(Message::DiffInExternalTool { paths: selected_merged_paths.cloned(), base: DiffBase::MergeResolution }),
                                    { merge_resolution_label }
                                },
                            }
                            if !to_lock.is_empty() {
                                ContextMenuItem {
                                    class: "px-4 py-1 hover:bg-primary",
                                    index: lock_index,
                                    value: "".to_string(),
                                    on_select: move |_| send_workspace_msg.call(Message::LockFiles { paths: to_lock.clone() }),
                                    { lock_label }
                                },
                            }
                            if !to_release.is_empty() {
                                ContextMenuItem {
                                    class: "px-4 py-1 hover:bg-primary",
                                    index: release_index,
                                    value: "".to_string(),
                                    on_select: move |_| send_workspace_msg.call(Message::ReleaseLocks { paths: to_release.clone() }),
                                    { release_label }
                                },
                            }
                        }
                    }
                }
            }
        }
    }
}

struct LockBadge {
    class: &'static str,
    label: String,
    title: String,
    is_locked: bool,
}

impl LockBadge {
    fn new(file_lock: &FileLock, workspace: &Workspace, user_emails_by_id: &HashMap<UserId, String>) -> Self {
        let destination = &file_lock.destination.full_branch_name;
        match &file_lock.lock {
            None => Self {
                class: "badge-warning",
                label: "Not locked".to_string(),
                title: format!("Needs a lock toward {destination}, which committing takes if nobody else has it"),
                is_locked: false,
            },
            Some(lock) if lock.lock_type == LockType::Retained => Self {
                class: "badge-warning",
                label: "Retained".to_string(),
                title: format!("Retained by a commit until it reaches {destination}. It can be locked again from that commit's version"),
                is_locked: false,
            },
            Some(lock) if lock.user_id == workspace.user_id => Self {
                class: "badge-success",
                label: "Locked".to_string(),
                title: match lock.workspace_id == workspace.workspace_id {
                    true => format!("Locked by you toward {destination}, in this workspace"),
                    false => format!("Locked by you toward {destination}, in another of your workspaces"),
                },
                is_locked: true,
            },
            Some(lock) => {
                let user = user_emails_by_id.get(&lock.user_id).cloned().unwrap_or_else(|| "someone else".to_string());
                Self {
                    class: "badge-error",
                    label: format!("Locked by {user}"),
                    title: format!("Locked by {user} toward {destination}"),
                    is_locked: true,
                }
            },
        }
    }
}
