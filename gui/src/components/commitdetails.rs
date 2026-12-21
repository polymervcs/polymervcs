use std::{collections::HashMap, path::PathBuf};

use common::{client::findcommits::find_commit_changes, db::{commit::{Commit, CommitId}, diff::TreeChanges, user::UserId}, paths::RepoPath};
use dioxus::{fullstack::Loader, prelude::*};
use dioxus_primitives::context_menu::{ContextMenu, ContextMenuContent, ContextMenuItem, ContextMenuTrigger};
use jiff::tz::TimeZone;

use crate::{components::{mergeitemgroup::MergeItemGroup, select::{Select, Selection, use_select_attributes, use_selection}}, views::workspace::{Message, SendWorkspaceMsg}};

#[component]
pub fn CommitDetails(
    send_workspace_msg: SendWorkspaceMsg,
    workspace_dir: ReadSignal<PathBuf>,
    commit: ReadSignal<Commit>,
    branch_name: String,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    let user_id = (&*commit.read()).user_id;
    let user = match user_emails_by_id.read().get(&user_id) {
        Some(email) => email.clone(),
        None => user_id.to_string(),
    };
    let creation_time = (&*commit.read()).creation_time.to_zoned_datetime(TimeZone::system()).strftime("%Y-%m-%d %-I:%M:%S%P").to_string();
    let parent_commit_id = (&*commit.read()).parent_commit_id;

    let commit_id = use_memo(move || commit.read().commit_id);
    let changes = use_resource(move || async move { find_commit_changes(&*workspace_dir.read(), &commit_id()).await });

    let mut changed_open = use_signal(|| true);
    let mut added_open = use_signal(|| true);
    let mut deleted_open = use_signal(|| true);
    let mut renamed_open = use_signal(|| true);

    // In the order the groups are shown. Closed groups don't show their rows, so shift-click ranges skip over them.
    let change_paths = use_memo(move || {
        let Some(Ok(changes)) = &*changes.read() else { return vec![] };
        [
            (changes.changed.clone(), changed_open()),
            (changes.added.clone(), added_open()),
            (changes.deleted.clone(), deleted_open()),
            (renamed_paths(changes), renamed_open()),
        ]
            .into_iter()
            .filter(|(_, open)| *open)
            .flat_map(|(paths, _)| paths)
            .collect::<Vec<_>>()
    });
    let mut selection = use_selection();
    // Another commit can change the same paths, which shouldn't stay selected
    use_effect(move || {
        commit_id();
        selection.write().clear();
    });

    rsx! {
        div { class: "flex flex-col gap-4 text-sm",
            div {
                div { class: "flex items-baseline gap-2",
                    h3 { class: "shrink-0 text-base font-bold",
                        "Commit "
                        span { class: "text-primary", "{(&*commit.read()).commit_id}" }
                    }
                    span { class: "truncate opacity-70", title: "{branch_name}", "{branch_name}" }
                }
                p { class: "opacity-70 break-words", "by {user} on {creation_time}" }
            }
            div {
                div { class: "flex items-center justify-between mb-1",
                    h3 { class: "font-bold", "Message" }
                    button {
                        class: "btn btn-sm",
                        onclick: move |_| send_workspace_msg.call(Message::EditCommitMessage { commit }),
                        "Edit"
                    }
                }
                // Keeps the message's own line breaks, and wraps anything too long for the panel
                p { class: "whitespace-pre-wrap break-words", "{(&*commit.read()).message}" }
            }
            div {
                h3 { class: "font-bold mb-1", "Changes" }
                match &*changes.read() {
                    _ if changes.pending() => rsx! { span { class: "loading loading-xs loading-spinner text-primary" } },
                    None => rsx! {},
                    Some(Err(err)) => rsx! { p { class: "text-error break-words", "Couldn't find the changes: {err}" } },
                    Some(Ok(changes)) if changes.is_empty() => rsx! { p { class: "opacity-70", "Nothing changed" } },
                    Some(Ok(changes)) => {
                        let old_paths = changes.renamed.iter().chain(&changes.renamed_and_changed)
                            .map(|rename| (rename.new_path.clone(), rename.old_path.clone()))
                            .collect::<HashMap<_, _>>();
                        let dir_paths = changes.dir_paths.clone();
                        let commit_id = commit_id();
                        let render_item = Callback::new(move |path: RepoPath| {
                            let old_path = old_paths.get(&path).cloned();
                            let is_dir = dir_paths.contains(&path);
                            rsx! {
                                CommitChangeItem { send_workspace_msg, commit_id, has_parent: parent_commit_id.is_some(), path, old_path, is_dir, keys: change_paths, selection }
                            }
                        });
                        rsx! {
                            div { class: "grid grid-cols-1 gap-2",
                                // One selection across the groups, so a range can run from one group into the next
                                Select::<RepoPath> { keys: change_paths, selection,
                                    MergeItemGroup {
                                        group_name: "Changed items".to_string(),
                                        badge_class: "badge-info".to_string(),
                                        badge_letter: "C".to_string(),
                                        paths: changes.changed.clone(),
                                        render_item,
                                        default_open: changed_open(),
                                        on_open_change: move |open: bool| changed_open.set(open),
                                    },
                                    MergeItemGroup {
                                        group_name: "Added items".to_string(),
                                        badge_class: "badge-primary".to_string(),
                                        badge_letter: "A".to_string(),
                                        paths: changes.added.clone(),
                                        render_item,
                                        default_open: added_open(),
                                        on_open_change: move |open: bool| added_open.set(open),
                                    },
                                    MergeItemGroup {
                                        group_name: "Deleted items".to_string(),
                                        badge_class: "badge-error".to_string(),
                                        badge_letter: "D".to_string(),
                                        paths: changes.deleted.clone(),
                                        render_item,
                                        default_open: deleted_open(),
                                        on_open_change: move |open: bool| deleted_open.set(open),
                                    },
                                    MergeItemGroup {
                                        group_name: "Renamed items".to_string(),
                                        badge_class: "badge-secondary".to_string(),
                                        badge_letter: "R".to_string(),
                                        paths: renamed_paths(changes),
                                        render_item,
                                        default_open: renamed_open(),
                                        on_open_change: move |open: bool| renamed_open.set(open),
                                    },
                                }
                            }
                        }
                    },
                }
            }
        }
    }
}

// Renamed and changed items go with the renamed ones, as in Pending Changes
fn renamed_paths(changes: &TreeChanges) -> Vec<RepoPath> {
    let mut paths = changes.renamed.iter().chain(&changes.renamed_and_changed).map(|rename| rename.new_path.clone()).collect::<Vec<_>>();
    paths.sort();
    paths
}

#[component]
fn CommitChangeItem(
    send_workspace_msg: SendWorkspaceMsg,
    commit_id: CommitId,
    has_parent: bool,
    path: RepoPath,
    old_path: Option<RepoPath>,
    is_dir: bool,
    keys: ReadSignal<Vec<RepoPath>>,
    selection: Signal<Selection<RepoPath>>,
) -> Element {
    let select_attributes = use_select_attributes(path.clone(), keys, selection);

    let selected_count = selection.read().selected_count();
    let diff_label = match (has_parent, selected_count > 1) {
        (false, _) => "Diff".to_string(),
        (true, true) => format!("Diff {selected_count} items to parent commit"),
        (true, false) => "Diff to parent commit".to_string(),
    };
    // Folders in a bigger selection are skipped when diffing
    let can_diff = has_parent && (selected_count > 1 || !is_dir);
    let diff_class = if can_diff {
        "px-4 py-1 hover:bg-primary"
    } else {
        "px-4 py-1 opacity-50 cursor-not-allowed"
    };

    rsx! {
        li { class: "list-row py-0.5 pl-13 break-all aria-selected:bg-primary/25 aria-selected:rounded-none", ..select_attributes,
            div { class: "col-span-full",
                ContextMenu {
                    ContextMenuTrigger {
                        "{path}"
                        if let Some(old_path) = old_path {
                            span { class: "text-xs opacity-60 ml-2", "from {old_path}" }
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
                                on_select: move |_| send_workspace_msg.call(Message::DiffCommitInExternalTool { commit_id, paths: selection.read().selected_in_order(&keys.read()) }),
                                { diff_label }
                            },
                        }
                    }
                }
            }
        }
    }
}
