use common::db::commit::Commit;
use dioxus::prelude::*;

#[component]
pub fn DeleteCommit(
    commit: ReadSignal<Commit>,
    is_working_parent: bool,
    has_pending_changes: bool,
    on_confirm: Action<(ReadSignal<Commit>,), ()>,
) -> Element {
    let is_blocked = is_working_parent && has_pending_changes;

    rsx! {
        div { class: "flex flex-col gap-4",
            p { "Delete commit {(&*commit.read()).commit_id.0}, \"{(&*commit.read()).message}\"? This can't be undone." }
            if is_blocked {
                p { class: "text-xs text-error", "The workspace is on this commit, so its pending changes must be committed or undone first." }
            } else if is_working_parent {
                p { class: "text-xs opacity-70", "The workspace is on this commit, so it will move back to the commit before it." }
            }
            button {
                class: "btn btn-error self-end",
                r#type: "button",
                disabled: is_blocked,
                onclick: move |_| { on_confirm.call(commit) },
                "Delete"
            }
        }
    }
}
