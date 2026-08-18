use dioxus::prelude::*;

#[component]
pub fn Plus(class: Option<String>) -> Element {
    rsx! {
        svg {
            class: class,
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.5",
            view_box: "0 0 24 24",
            xmlns: "http://www.w3.org/2000/svg",
            path {
                d: "M12 4.5v15m7.5-7.5h-15",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}
