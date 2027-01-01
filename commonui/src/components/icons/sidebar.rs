use dioxus::prelude::*;

#[component]
pub fn Sidebar(class: Option<String>) -> Element {
    rsx! {
        svg {
            class: class,
            fill: "none",
            stroke: "currentColor",
            stroke_width: "1.5",
            view_box: "0 0 24 24",
            xmlns: "http://www.w3.org/2000/svg",
            path {
                d: "M9 3.75v16.5M6 3.75h12A2.25 2.25 0 0 1 20.25 6v12A2.25 2.25 0 0 1 18 20.25H6A2.25 2.25 0 0 1 3.75 18V6A2.25 2.25 0 0 1 6 3.75Z",
                stroke_linecap: "round",
                stroke_linejoin: "round",
            }
        }
    }
}
