use dioxus::prelude::*;

use crate::components::branchexplorer::{AnchorRectMap, ArrowAnchor, CommitParentMap, ForkParentMap};

/// The arrowhead marker's length and width. Marker units are stroke widths, and the stroke
/// is 1px, so this is in px.
const ARROWHEAD_SIZE: f64 = 9.0;

/// How long the straight run is that each fork arrow finishes on. A curve is only exactly
/// aligned with the arrowhead at its very last point, so a fork that curved all the way in
/// would still be bending where it meets the arrowhead's base, entering it at an angle.
const FORK_LEAD_IN: f64 = 2.0 * ARROWHEAD_SIZE;

#[component]
pub fn arrows(
    anchor_rects: Resource<AnchorRectMap>,
    commit_parents: CommitParentMap,
    fork_parents: ForkParentMap,
) -> Element {

    let Some(rects) = &*anchor_rects.read() else { return rsx!{}; };

    let mut arrows = vec![];
    for (child, parent) in &commit_parents {
        let Some(child_rect) = rects.get(&ArrowAnchor::Commit(*child)) else { continue; };
        let Some(parent_rect) = rects.get(&ArrowAnchor::Commit(*parent)) else { continue; };
        arrows.push((child_rect, parent_rect));
    }

    let mut fork_arrows = vec![];
    for (child, parent) in &fork_parents {
        let Some(child_rect) = rects.get(child) else { continue; };
        let Some(parent_rect) = rects.get(&ArrowAnchor::Commit(*parent)) else { continue; };
        let start = match child {
            ArrowAnchor::Commit(_) | ArrowAnchor::WorkingCommit => (child_rect.center().x, child_rect.min_y()),
            ArrowAnchor::BranchStart(_) => (child_rect.min_x(), child_rect.min_y()),
        };
        let end = (parent_rect.center().x, parent_rect.max_y());
        fork_arrows.push((start, end));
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
                marker_width: Some(ARROWHEAD_SIZE.to_string()),
                marker_height: Some(ARROWHEAD_SIZE.to_string()),
                orient: Some("auto-start-reverse"),
                path {
                    d: Some("M 0 0 L 10 5 L 0 10 z")
                }
            },
            for (child_rect, parent_rect) in arrows {
                {
                    let x1 = child_rect.min_x();
                    let y1 = child_rect.origin.y + child_rect.height() / 2.0;
                    let x2 = parent_rect.max_x();
                    let y2 = parent_rect.origin.y + parent_rect.height() / 2.0;
                    let mid_x = (x1 + x2) / 2.0;

                    rsx! {
                        path {
                            d: Some(format!("M {x1} {y1} C {mid_x} {y1}, {mid_x} {y2}, {x2} {y2}")),
                            fill: Some("none"),
                            marker_end: Some("url(#arrow)"),
                        }
                    }
                }
            },
            for ((x1, y1), (x2, y2)) in fork_arrows {
                {
                    let lead_in_y = y2 + FORK_LEAD_IN;
                    let mid_y = (y1 + lead_in_y) / 2.0;

                    rsx! {
                        path {
                            d: Some(format!("M {x1} {y1} C {x1} {mid_y}, {x2} {mid_y}, {x2} {lead_in_y} L {x2} {y2}")),
                            fill: Some("none"),
                            marker_end: Some("url(#arrow)"),
                        }
                    }
                }
            },
        }
    }
}