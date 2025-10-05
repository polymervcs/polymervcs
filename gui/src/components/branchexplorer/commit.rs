use common::client::findcommits::CommitDisplayData;
use dioxus::prelude::*;

use crate::components::{branchexplorer::CommitMountedDataMap, icons};

#[component]
pub fn commit(
    commit_display_data: CommitDisplayData,
    index: usize,
    last: usize,
    commit_mounted_data: Signal<CommitMountedDataMap>,
    bg_class: String,
    is_working_parent: bool,
) -> Element {
    
    let border_left = if index == 0 { "border-l-1 rounded-l-sm" } else { "" };
    let border_right = if index == last { "border-r-1 rounded-r-sm" } else { "" };

    let onmounted = move |e: Event<MountedData>| {
        let len = commit_mounted_data.read().len();
        if commit_mounted_data.read().contains_key(&len) { return; };
        commit_mounted_data.write().insert(len, e.data());
    };

    rsx! {
        div { class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(index + 1),
            if index == 0 {
                div { class: "absolute top-4 left-0 p-1 text-xs text-nowrap bg-info text-info-content rounded-sm",
                    { commit_display_data.branch_name }
                },
            },
            div { class: format!("bg-neutral h-1/4 w-full border-y-1 border-secondary {border_left} {border_right}") },
            div { class: "absolute flex justify-center items-center",
                onmounted,
                div { class: "badge badge-xl bg-primary border-none", 
                    if is_working_parent {
                        icons::home::home { class: "absolute text-primary-content" }
                    }
                },
            },
        }
    }
}