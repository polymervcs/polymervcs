use common::db::commit::CommitId;
use dioxus::{html::geometry::PixelsRect, prelude::*};

use crate::components::branchexplorer::{AnchorRectMap, ArrowAnchor, CommitParentMap, ForkParentMap};

/// The arrowhead marker's length and width. Marker units are stroke widths, and the stroke
/// is 1px, so this is in px.
const ARROWHEAD_SIZE: f64 = 9.0;

/// How long the straight run is that each fork arrow finishes on. A curve is only exactly
/// aligned with the arrowhead at its very last point, so a fork that curved all the way in
/// would still be bending where it meets the arrowhead's base, entering it at an angle.
const FORK_LEAD_IN: f64 = 2.0 * ARROWHEAD_SIZE;

/// How far a merge arrow between two commits on the same branch arches above them.
const MERGE_ARCH_HEIGHT: f64 = 2.0 * ARROWHEAD_SIZE;

#[component]
pub fn arrows(
    anchor_rects: Resource<AnchorRectMap>,
    commit_parents: CommitParentMap,
    fork_parents: ForkParentMap,
    merge_from_commit_id: Option<CommitId>,
) -> Element {

    let Some(rects) = &*anchor_rects.read() else { return rsx!{}; };

    let mut arrows = vec![];
    for (child, parent) in &commit_parents {
        let Some(child_rect) = rects.get(child) else { continue; };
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

    let merge_arrow = merge_from_commit_id.and_then(|merge_from_commit_id| {
        let working_rect = rects.get(&ArrowAnchor::WorkingCommit)?;
        let merge_from_rect = rects.get(&ArrowAnchor::Commit(merge_from_commit_id))?;
        Some(get_merge_arrow_path(working_rect, merge_from_rect))
    });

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
            marker {
                id: Some("merge-arrow"),
                class: "stroke-(--color-success) fill-(--color-success)",
                view_box: Some("0 0 10 10"),
                ref_x: Some("10"),
                ref_y: Some("5"),
                marker_units: Some("userSpaceOnUse"),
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
            if let Some(d) = merge_arrow {
                path {
                    class: "stroke-(--color-success)",
                    d: Some(d),
                    fill: Some("none"),
                    stroke_width: Some("2"),
                    stroke_dasharray: Some("0 5"),
                    stroke_linecap: Some("round"),
                    marker_end: Some("url(#merge-arrow)"),
                }
            },
        }
    }
}

fn get_merge_arrow_path(working_rect: &PixelsRect, merge_from_rect: &PixelsRect) -> String {
    let x1 = working_rect.center().x;
    let x2 = merge_from_rect.center().x;

    let (y1, y2, lead_in_y, control_y) = if merge_from_rect.max_y() <= working_rect.min_y() {
        // Merging from a branch above: leave the top, enter the bottom
        let (y1, y2) = (working_rect.min_y(), merge_from_rect.max_y());
        let lead_in_y = y2 + FORK_LEAD_IN;
        (y1, y2, lead_in_y, (y1 + lead_in_y) / 2.0)
    } else if merge_from_rect.min_y() >= working_rect.max_y() {
        // Merging from a branch below: leave the bottom, enter the top
        let (y1, y2) = (working_rect.max_y(), merge_from_rect.min_y());
        let lead_in_y = y2 - FORK_LEAD_IN;
        (y1, y2, lead_in_y, (y1 + lead_in_y) / 2.0)
    } else {
        // Merging from the same branch: arch over the commits in between
        let (y1, y2) = (working_rect.min_y(), merge_from_rect.min_y());
        let lead_in_y = y2 - FORK_LEAD_IN;
        (y1, y2, lead_in_y, y1.min(lead_in_y) - MERGE_ARCH_HEIGHT)
    };

    format!("M {x1} {y1} C {x1} {control_y}, {x2} {control_y}, {x2} {lead_in_y} L {x2} {y2}")
}