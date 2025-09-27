use dioxus::prelude::*;

#[component]
pub fn datecolumntitle(date: String) -> Element { 
    rsx! {
        div { class: "min-w-24 odd:bg-base-100 even:bg-base-200",
            grid_row_start: 1,
            div { class: "text-center text-sm",
                { date }
            }
        }
    }
}