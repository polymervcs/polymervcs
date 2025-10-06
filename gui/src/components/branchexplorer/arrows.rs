use dioxus::{logger::tracing, prelude::*};

use crate::components::branchexplorer::{CommitParentMap, CommitRectMap};

#[component]
pub fn arrows(
    commit_rects: Resource<CommitRectMap>,
    commit_parents: Resource<CommitParentMap>,
) -> Element {

    let Some(circles) = &*commit_rects.read() else { return rsx!{}; };
    let Some(parents) = &*commit_parents.read() else { return rsx!{}; };

    let mut arrows = vec![];
    for (child, parent) in parents {
        let Some(child_rect) = circles.get(child) else { continue; };
        let Some(parent_rect) = circles.get(parent) else { continue; };
        arrows.push((child_rect, parent_rect));
    }

    rsx! { 
        svg {
            class: "stroke-(--color-info) fill-(--color-info)",
            pointer_events: "none",
            height: Some("100%"),
            width: Some("100%"),
            marker {  
                id: Some("arrow"),
                view_box: Some("0 0 10 10"),
                ref_x: Some("10"),
                ref_y: Some("5"),
                marker_width: Some("9"),
                marker_height: Some("9"),
                orient: Some("auto-start-reverse"),
                path {
                    d: Some("M 0 0 L 10 5 L 0 10 z")
                }
            },
            for (child_rect, parent_rect) in arrows {
                line {
                    x1: Some((child_rect.min_x()).to_string()),
                    y1: Some((child_rect.origin.y + child_rect.height() / 2.0).to_string()),
                    x2: Some((parent_rect.max_x()).to_string()),
                    y2: Some((parent_rect.origin.y + parent_rect.height() / 2.0).to_string()),
                    marker_end: Some("url(#arrow)"),
                },
            },            
        }
    }
}