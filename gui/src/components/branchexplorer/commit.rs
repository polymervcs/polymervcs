use dioxus::prelude::*;

use crate::components::branchexplorer::CommitPosition;

#[component]
pub fn commit(
    commit_position: CommitPosition
) -> Element {
    let border_modifyer = match commit_position {
        CommitPosition::First => "border-l-2 rounded-l-sm",
        CommitPosition::InBetween => "",
        CommitPosition::Last => "border-r-2 rounded-r-sm",
    };

    rsx! {
        div { class: "relative h-12 w-12 flex justify-center items-center",
            div { class: format!("bg-neutral h-1/4 w-full border-y-2 border-secondary {border_modifyer}") },
            div { class: "absolute inset-0 flex justify-center items-center",
                div { class: "badge badge-xl bg-primary border-none" },
            },
        }
    }
}