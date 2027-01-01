use std::collections::HashMap;

use common::{auth::permission::PermissionType, db::lock::{LockId, LockType}, paths::RepoPath};
use dioxus::prelude::*;

use crate::{api::protected::{locks::{get_all_lock_details, post_release_locks, post_remove_locks}, permissions::get_permissions_for_user, serviceusers::get_all_service_users, users::get_all_users}, uicomponents::hooks::uselocalstorageloginsession::use_local_storage_login_session};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Done(String),
    Failed(String),
}

#[derive(Clone, Copy, PartialEq)]
enum LockAction {
    Release,
    Remove,
}

#[derive(Clone, PartialEq)]
struct LockRow {
    lock_id: LockId,
    path: RepoPath,
    is_locked: bool,
    is_committed: bool,
    destination: String,
    holder: String,
    // Who has it Locked, or for a Retained lock, who last had it
    user: String,
    since_date: String,
    since: String,
    can_release: bool,
}

#[component]
pub fn Locks() -> Element {
    let mut component_state = use_signal(|| ComponentState::None);
    let mut pending_action = use_signal(|| Option::<(LockRow, LockAction)>::None);
    let login_session = use_local_storage_login_session();
    let Some(login_session) = login_session.get() else { return rsx! { }};
    let user_id = login_session.user.id;

    let mut locks_resource = use_resource(move || async move {
        dioxus::Ok(get_all_lock_details().await?)
    });
    let permissions_resource = use_resource(move || async move {
        dioxus::Ok(get_permissions_for_user(user_id).await?)
    });
    let user_names_resource = use_resource(move || async move {
        let users = get_all_users().await.unwrap_or_default();
        let service_users = get_all_service_users().await.unwrap_or_default();
        users.into_iter().map(|user| (user.id, user.email))
            .chain(service_users.into_iter().map(|service_user| (service_user.id, service_user.name.into())))
            .collect::<HashMap<_, _>>()
    });

    let locks = locks_resource.suspend()?;
    let permissions = permissions_resource.suspend()?;
    let user_names = user_names_resource.suspend()?;

    let load_error = use_memo(move || {
        match (locks.read().as_ref(), permissions.read().as_ref()) {
            (Err(err), _) |
            (_, Err(err)) => Some(err.clone()),
            (_, _) => None,
        }
    });

    let rows = use_memo(move || {
        let Ok(locks) = &*locks.read() else { return vec![]; };
        let permissions = match &*permissions.read() {
            Ok(permissions) => permissions.clone(),
            Err(_) => Default::default(),
        };
        let can_release_any = permissions.contains(&PermissionType::LockRelease);
        let can_release_own = permissions.contains(&PermissionType::LockReleaseOwn);

        locks.iter().map(|details| {
            let lock = &details.lock;
            LockRow {
                lock_id: lock.lock_id,
                path: lock.file_path.clone(),
                is_locked: lock.lock_type == LockType::Locked,
                is_committed: lock.holder_commit_id.is_some(),
                destination: details.destination_full_branch_name.clone(),
                holder: details.holder_full_branch_name.clone(),
                user: user_names.read().get(&lock.user_id).cloned().unwrap_or_else(|| lock.user_id.to_string()),
                since_date: lock.creation_time.strftime("%Y-%m-%d").to_string(),
                since: lock.creation_time.strftime("%Y-%m-%d %H:%M UTC").to_string(),
                can_release: can_release_any || (can_release_own && lock.user_id == user_id),
            }
        }).collect::<Vec<_>>()
    });

    let release_note = use_memo(move || {
        let Ok(permissions) = &*permissions.read() else { return None; };
        match (permissions.contains(&PermissionType::LockRelease), permissions.contains(&PermissionType::LockReleaseOwn)) {
            (true, _) => None,
            (false, true) => Some("You can release your own locks, but only a role with \"Release and remove any file lock\" can release other people's."),
            (false, false) => Some("You can see the file locks, but only a role with \"Release and remove any file lock\" can release them."),
        }
    });

    let onconfirm = move |_| async move {
        let Some((row, action)) = pending_action.cloned() else { return; };

        pending_action.set(None);
        component_state.set(ComponentState::Working);

        let result = match action {
            LockAction::Release => post_release_locks(vec![row.lock_id]).await,
            LockAction::Remove => post_remove_locks(vec![row.lock_id]).await,
        };
        match result {
            Ok(()) => {
                let done = match action {
                    LockAction::Release => format!("Released the lock on {}", row.path),
                    LockAction::Remove => format!("Removed the lock on {}", row.path),
                };
                info!("{done}");
                component_state.set(ComponentState::Done(done));
                locks_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let working = *component_state.read() == ComponentState::Working;

    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "File Locks"
                }

                if let ComponentState::Failed(message) = &*component_state.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{message}" },
                    }
                }
                if let ComponentState::Done(message) = &*component_state.read() {
                    div {
                        class: "alert alert-success", role: "alert",
                        span { "{message}" },
                    }
                }
                if let Some(err) = &*load_error.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{err}" },
                    }
                }

                div {
                    class: "overflow-x-auto",
                    table {
                        class: "table",
                        thead {
                            tr {
                                th { "File" }
                                th { "Status" }
                                th { "Toward" }
                                th { "Held on" }
                                th { "Held by" }
                                th { "Since" }
                                th { }
                            }
                        }
                        tbody {
                            for row in &*rows.read() {
                                tr {
                                    key: "{row.lock_id.0}",
                                    td {
                                        class: "align-top",
                                        code {
                                            class: "font-mono",
                                            for (i, name) in row.path.iter().enumerate() {
                                                "{name}"
                                                if i + 1 < row.path.len() { "/" }
                                                wbr {}
                                            }
                                        }
                                    }
                                    td {
                                        class: "align-top",
                                        if row.is_locked {
                                            span { class: "badge badge-success badge-sm", "Locked" }
                                        } else {
                                            span {
                                                class: "badge badge-warning badge-sm",
                                                title: "Held by a commit on {row.holder} until it reaches {row.destination}",
                                                "Retained"
                                            }
                                        }
                                    }
                                    td {
                                        class: "align-top",
                                        code { class: "font-mono", "{row.destination}" }
                                    }
                                    td {
                                        class: "align-top",
                                        code { class: "font-mono", "{row.holder}" }
                                    }
                                    td {
                                        class: if row.is_locked { "align-top" } else { "align-top opacity-50" },
                                        title: if !row.is_locked { "Last held by" },
                                        "{row.user}"
                                    }
                                    td {
                                        class: "align-top whitespace-nowrap",
                                        title: "{row.since}",
                                        "{row.since_date}"
                                    }
                                    td {
                                        class: "text-right align-top",
                                        if row.can_release {
                                            if row.is_locked {
                                                button {
                                                    class: "btn btn-ghost btn-sm",
                                                    r#type: "button",
                                                    disabled: working,
                                                    onclick: {
                                                        let row = row.clone();
                                                        move |_| pending_action.set(Some((row.clone(), LockAction::Release)))
                                                    },
                                                    "Release"
                                                }
                                            }
                                            button {
                                                class: "btn btn-ghost btn-sm text-error",
                                                r#type: "button",
                                                disabled: working,
                                                onclick: {
                                                    let row = row.clone();
                                                    move |_| pending_action.set(Some((row.clone(), LockAction::Remove)))
                                                },
                                                "Remove"
                                            }
                                        }
                                    }
                                }
                            }
                            if rows.read().is_empty() {
                                tr {
                                    td {
                                        class: "text-center opacity-70",
                                        colspan: "7",
                                        "There are no file locks"
                                    }
                                }
                            }
                        }
                    }
                }

                if let Some(note) = *release_note.read() {
                    p {
                        class: "text-sm opacity-70",
                        "{note}"
                    }
                }
            }
        }

        if let Some((row, action)) = &*pending_action.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        match action {
                            LockAction::Release => "Release lock",
                            LockAction::Remove => "Remove lock",
                        }
                    }
                    p {
                        class: "py-4",
                        match (action, row.is_committed) {
                            (LockAction::Release, true) => format!("{} will no longer hold the lock on {}. Its version committed on {} keeps the lock Retained until it reaches {}.", row.user, row.path, row.holder, row.destination),
                            (LockAction::Release, false) => format!("{} will no longer hold the lock on {}. Nothing of it has been committed, so the lock is removed and anyone can lock the file from the latest version on {}.", row.user, row.path, row.destination),
                            (LockAction::Remove, _) => format!("The lock on {} toward {} will be deleted, even where a commit on {} retains it. Anyone can then lock the file from the latest version on {}. This cannot be undone.", row.path, row.destination, row.holder, row.destination),
                        }
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| pending_action.set(None),
                            "Cancel"
                        }
                        button {
                            class: if *action == LockAction::Remove { "btn btn-error" } else { "btn btn-submit" },
                            r#type: "button",
                            onclick: onconfirm,
                            match action {
                                LockAction::Release => "Release",
                                LockAction::Remove => "Remove",
                            }
                        }
                    }
                }
            }
        }
    }
}
