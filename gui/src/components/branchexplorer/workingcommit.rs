use dioxus::prelude::*;

use crate::components::{branchexplorer::{branchname, AnchorMountedDataMap, ArrowAnchor}, icons};

#[component]
pub fn working_commit(
    branch_name: String,
    show_as_first: bool,
    show_as_last: bool,
    anchor_mounted_data: Signal<AnchorMountedDataMap>,
    bg_class: String,
    grid_column_start: usize,
    grid_row_start: usize,
    has_pending_changes: bool,
) -> Element {

    let border_left = if show_as_first { "border-l-1 rounded-l-sm" } else { "" };
    let border_right = if show_as_last { "border-r-1 rounded-r-sm" } else { "" };
    // Only stand out from regular commits once there is pending work to commit
    let (badge_colors, icon_color) = if has_pending_changes {
        ("bg-secondary border-secondary-content", "text-secondary-content")
    } else {
        ("bg-primary border-primary-content", "text-primary-content")
    };

    let onmounted = move |e: Event<MountedData>| {
        anchor_mounted_data.write().insert(ArrowAnchor::WorkingCommit, e.data());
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
                div { class: format!("badge badge-xl border-2 border-dotted {badge_colors}"),
                    icons::home::home { class: format!("absolute {icon_color}") }
                },
            },
        }
    }
}
