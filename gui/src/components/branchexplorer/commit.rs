use common::client::CommitDisplayData;
use dioxus::prelude::*;

use crate::components::{branchexplorer::CommitMountedDataMap, icons};

#[component]
pub fn commit(
    commit_display_data: CommitDisplayData,
    show_as_first: bool,
    show_as_last: bool,
    commit_mounted_data: Signal<CommitMountedDataMap>,
    bg_class: String,
    grid_column_start: usize,
    grid_row_start: usize,
    is_working_parent: bool,
) -> Element {
    
    let border_left = if show_as_first { "border-l-1 rounded-l-sm" } else { "" };
    let border_right = if show_as_last { "border-r-1 rounded-r-sm" } else { "" };

    let onmounted = move |e: Event<MountedData>| {
        let len = commit_mounted_data.read().len();
        if commit_mounted_data.read().contains_key(&len) { return; };
        commit_mounted_data.write().insert(len, e.data());
    };

    rsx! {
        div { class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(grid_column_start),
            grid_row_start: Some(grid_row_start),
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