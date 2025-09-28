use dioxus::prelude::*;

use crate::components::branchexplorer::{CommitPosition, CommitMountedDataMap};

#[component]
pub fn commit(
    commit_position: CommitPosition,
    branch_name: String,
    //commit: common::db::commit::Commit,
    commit_mounted_data: Signal<CommitMountedDataMap>,
) -> Element {
    let border_modifyer = match &commit_position {
        CommitPosition::First => "border-l-1 rounded-l-sm",
        CommitPosition::InBetween => "",
        CommitPosition::Last => "border-r-1 rounded-r-sm",
    };

    let onmounted = move |e: Event<MountedData>| {
        let len = commit_mounted_data.read().len();
        if commit_mounted_data.read().contains_key(&len) { return; };

        let mut commit_rects = commit_mounted_data.write();
        commit_rects.insert(len, e.data());
    };

    rsx! {
        div { class: "relative h-24 pt-8 w-12 flex justify-center items-center",
            if let CommitPosition::First = commit_position {
                div { class: "absolute top-4 left-0 p-1 text-xs text-nowrap bg-info text-info-content rounded-sm",
                    { branch_name }
                },
            },
            div { class: format!("bg-neutral h-1/4 w-full border-y-1 border-secondary {border_modifyer}") },
            div { class: "absolute flex justify-center items-center",
                onmounted,
                div { class: "badge badge-xl bg-primary border-none", },
            },
        }
    }
}