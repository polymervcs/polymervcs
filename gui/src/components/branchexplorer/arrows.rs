use dioxus::{logger::tracing, prelude::*};

use crate::components::branchexplorer::CommitRectMap;

#[component]
pub fn arrows(
    commit_rects: Resource<CommitRectMap>,
) -> Element {

    let Some(circles) = &*commit_rects.read() else { return rsx!{}; };

    for (_, rect) in circles {
        tracing::debug!("rect={:?}", rect);
    }

    rsx! { 
        svg {
            height: Some("100%"),
            width: Some("100%"),
            stroke: Some("#ff0000"),
            for (_, rect) in circles {
                circle {
                    cx: rect.origin.x + rect.width() / 2.0,
                    cy: rect.origin.y + rect.height() / 2.0,
                    r: 8,
                }
            }
        }
    }
}