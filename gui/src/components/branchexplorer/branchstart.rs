use common::client::BranchDisplayData;
use dioxus::prelude::*;

use crate::components::branchexplorer::{branchname, AnchorMountedDataMap, ArrowAnchor};

#[component]
pub fn branch_start(
    branch_display_data: BranchDisplayData,
    branch_name: String,
    anchor_mounted_data: Signal<AnchorMountedDataMap>,
    bg_class: String,
    grid_column_start: usize,
    grid_row_start: usize,
    show_as_last: bool,
) -> Element {
    let border_right = if show_as_last { "border-r-1 rounded-r-sm" } else { "" };

    let branch_id = branch_display_data.branch.branch_id;
    let onmounted = move |e: Event<MountedData>| {
        anchor_mounted_data.write().insert(ArrowAnchor::BranchStart(branch_id), e.data());
    };

    rsx! {
        div { class: format!("relative {bg_class} h-24 pt-8 flex justify-center items-center"),
            grid_column_start: Some(grid_column_start),
            grid_row_start: Some(grid_row_start),
            branchname::branch_name { name: branch_name },
            div { class: format!("bg-neutral h-1/4 w-full border-y-1 border-secondary border-l-1 rounded-l-sm {border_right}"),
                onmounted,
            },
            div { class: "absolute h-8 flex justify-center items-center", },
        }
    }
}