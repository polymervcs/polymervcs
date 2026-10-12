use dioxus::prelude::*;
use dioxus_primitives::collapsible::{Collapsible, CollapsibleContent, CollapsibleTrigger};

use crate::components::icons;

#[component]
pub fn MergeItemGroup(
    group_name: String,
    badge_class: String,
    badge_letter: String,
    paths: Vec<String>,
    // Renders an item from its path, e.g. to give it a context menu; otherwise the path is shown as is
    #[props(default)]
    render_item: Option<Callback<String, Element>>,
) -> Element {
    if paths.is_empty() { return rsx! {} };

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
                    for path in paths {
                        li {
                            class: "list-row py-0.5 pl-13",
                            match render_item {
                                Some(render_item) => render_item.call(path),
                                None => rsx! { { path } },
                            }
                        },
                    }
                }
            }
        }
    }
}
