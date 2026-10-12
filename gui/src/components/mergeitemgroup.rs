use common::db::op::merge::MergeFile;
use dioxus::prelude::*;
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};

use crate::components::icons;

#[component]
pub fn MergeItemGroup(
    group_name: String,
    badge_class: String,
    badge_letter: String,
    merge_items: Vec<MergeFile>,
) -> Element {
    if merge_items.is_empty() { return rsx! {} };

    rsx! {
        Collapsible {
            default_open: true,
            CollapsibleTrigger {
                div {
                    class: "flex flex-row px-1 gap-2 justify-center items-center",
                    icons::arrowsupdown::arrows_up_down { },
                    div {
                        class: format!("badge badge-xs font-medium {badge_class}"),
                        { badge_letter }
                    },
                    { group_name },
                }
            },
            CollapsibleContent {
                ul { class: "list",
                    for merge_item in merge_items {
                        li {
                            class: "list-row py-0.5 pl-13",
                            { merge_item.path }
                        },
                    }
                }
            }
        }
    }
}
