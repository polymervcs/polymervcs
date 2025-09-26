use dioxus::prelude::*;

#[component]
pub fn datecolumntitle(date: String) -> Element { 
    rsx! {
        div { class: "row-start-1 min-w-24 odd:bg-base-100 even:bg-base-200",
            div { class: "text-center text-sm",
                { date }
            }
        }
    }
}