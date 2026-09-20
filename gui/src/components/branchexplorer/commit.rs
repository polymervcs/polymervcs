use common::client::CommitDisplayData;
use dioxus::prelude::*;

use crate::components::{branchexplorer::{branchname, AnchorMountedDataMap, ArrowAnchor}, icons};

#[component]
pub fn commit(
    commit_display_data: CommitDisplayData,
    branch_name: String,
    show_as_first: bool,
    show_as_last: bool,
    anchor_mounted_data: Signal<AnchorMountedDataMap>,
    bg_class: String,
    grid_column_start: usize,
    grid_row_start: usize,
    is_working_parent: bool,
) -> Element {
    
    let border_left = if show_as_first { "border-l-1 rounded-l-sm" } else { "" };
    let border_right = if show_as_last { "border-r-1 rounded-r-sm" } else { "" };

    let commit_id = commit_display_data.commit.commit_id;
    let onmounted = move |e: Event<MountedData>| {
        anchor_mounted_data.write().insert(ArrowAnchor::Commit(commit_id), e.data());
    };

    rsx! {
        div { class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(grid_column_start),
            grid_row_start: Some(grid_row_start),
            if show_as_first {
                branchname::branch_name { name: branch_name }
            }
            div { class: format!("bg-neutral h-1/4 w-full border-y-1 border-primary {border_left} {border_right}") },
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