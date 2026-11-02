use common::db::commit::CommitId;
use dioxus::{html::geometry::PixelsRect, prelude::*};

use crate::components::branchexplorer::{AnchorRectMap, ArrowAnchor, CommitParentMap, ForkParentMap, MergeParentMap};

/// The arrowhead marker's length and width. Marker units are stroke widths, and the stroke
/// is 1px, so this is in px.
const ARROWHEAD_SIZE: f64 = 9.0;

/// How long the straight run is that each fork arrow finishes on. A curve is only exactly
/// aligned with the arrowhead at its very last point, so a fork that curved all the way in
/// would still be bending where it meets the arrowhead's base, entering it at an angle.
const FORK_LEAD_IN: f64 = 2.0 * ARROWHEAD_SIZE;

/// How far above the child a merge arrow between two commits on the same branch pulls its
/// arch. The arch itself peaks at a little under half of this.
const MERGE_ARCH_HEIGHT: f64 = 4.0 * ARROWHEAD_SIZE;

/// How far a merge arrowhead sits above where a commit parent arrowhead would, so the two
/// stay apart on a commit that is both.
const MERGE_ARROWHEAD_OFFSET: f64 = 1.5 * ARROWHEAD_SIZE;

/// The largest radius of the U-turn a merge arrow makes back into its lead-in, when the
/// commit it was merged from is no further left than the child and it has to cross over.
const MERGE_TURN_RADIUS: f64 = 4.0 * ARROWHEAD_SIZE;

/// How far along its tangents a cubic Bezier's control points sit, as a fraction of the
/// radius, to approximate a quarter circle (or of each semi-axis, a quarter ellipse).
const QUARTER_CIRCLE_KAPPA: f64 = 0.5523;

#[component]
pub fn arrows(
    anchor_rects: Resource<AnchorRectMap>,
    commit_parents: CommitParentMap,
    fork_parents: ForkParentMap,
    merge_parents: MergeParentMap,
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

    let mut merge_arrows = vec![];
    for (child, merge_from_commit_id) in &merge_parents {
        let Some(child_rect) = rects.get(child) else { continue; };
        let Some(merge_from_rect) = rects.get(&ArrowAnchor::Commit(*merge_from_commit_id)) else { continue; };
        merge_arrows.push(get_merge_arrow_path(child_rect, merge_from_rect));
    }

    let pending_merge_arrow = merge_from_commit_id.and_then(|merge_from_commit_id| {
        let working_rect = rects.get(&ArrowAnchor::WorkingCommit)?;
        let merge_from_rect = rects.get(&ArrowAnchor::Commit(merge_from_commit_id))?;
        Some(get_merge_arrow_path(working_rect, merge_from_rect))
    });

    rsx! {
        svg {
            // overflow-visible, as the overlay is only the size of the visible area when the explorer scrolls
            class: "overflow-visible stroke-(--color-info) fill-(--color-info)",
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
            for d in merge_arrows {
                path {
                    class: "stroke-(--color-success)",
                    d: Some(d),
                    fill: Some("none"),
                    marker_end: Some("url(#merge-arrow)"),
                }
            },
            if let Some(d) = pending_merge_arrow {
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

fn get_merge_arrow_path(child_rect: &PixelsRect, merge_from_rect: &PixelsRect) -> String {
    let x1 = child_rect.center().x;
    // The arrowhead goes where a commit parent arrowhead would, on the right pointing left, only raised
    let x2 = merge_from_rect.max_x();
    let y2 = merge_from_rect.center().y - MERGE_ARROWHEAD_OFFSET;
    let lead_in_x = x2 + FORK_LEAD_IN;

    let is_above = merge_from_rect.max_y() <= child_rect.min_y();
    let is_below = merge_from_rect.min_y() >= child_rect.max_y();
    // Leave the bottom heading down for a branch below, otherwise the top heading up
    let (y1, direction) = if is_below { (child_rect.max_y(), 1.0) } else { (child_rect.min_y(), -1.0) };
    // Pulls the curve round to arrive heading left, from the side the child is on
    let end_control_x = lead_in_x + (x1 - lead_in_x) * QUARTER_CIRCLE_KAPPA;

    let curve = if !is_above && !is_below {
        // Merging from further back on the same branch: arch over the commits in between
        format!("C {x1} {}, {end_control_x} {y2}, {lead_in_x} {y2}", y1 - MERGE_ARCH_HEIGHT)
    } else if x1 > lead_in_x {
        // Merging from a branch above or below: one quarter ellipse round into the lead-in
        let start_control_y = y1 + (y2 - y1) * QUARTER_CIRCLE_KAPPA;
        format!("C {x1} {start_control_y}, {end_control_x} {y2}, {lead_in_x} {y2}")
    } else {
        // Merging from a branch above or below, from a commit no further left than the child:
        // cross over to the right of the lead-in, then U-turn back into it
        let radius = ((y2 - y1).abs() / 2.0).min(MERGE_TURN_RADIUS);
        let (turn_x, turn_y) = (lead_in_x + radius, y2 - direction * radius);
        let cross_y = (y1 + turn_y) / 2.0;
        let turn_control_y = turn_y + direction * radius * QUARTER_CIRCLE_KAPPA;
        let turn_control_x = lead_in_x + radius * QUARTER_CIRCLE_KAPPA;
        format!(
            "C {x1} {cross_y}, {turn_x} {cross_y}, {turn_x} {turn_y} \
             C {turn_x} {turn_control_y}, {turn_control_x} {y2}, {lead_in_x} {y2}"
        )
    };

    format!("M {x1} {y1} {curve} L {x2} {y2}")
}