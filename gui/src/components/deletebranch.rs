use common::{client::branch::WorkspaceBranchDeleteBlocker, db::branch::Branch};
use dioxus::prelude::*;

#[component]
pub fn DeleteBranch(
    branch: ReadSignal<Branch>,
    blocker: Option<WorkspaceBranchDeleteBlocker>,
    on_confirm: Action<(ReadSignal<Branch>,), ()>,
) -> Element {
    rsx! {
        div { class: "flex flex-col gap-4",
            p { "Delete branch \"{(&*branch.read()).name}\"? This can't be undone." }
            if let Some(blocker) = &blocker {
                p { class: "text-xs text-error", "{blocker}" }
            }
            button {
                class: "btn btn-error self-end",
                r#type: "button",
                disabled: blocker.is_some(),
                onclick: move |_| { on_confirm.call(branch) },
                "Delete"
            }
        }
    }
}
