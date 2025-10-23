use dioxus::prelude::*;

#[component]
pub fn datecolumntitle(
    date: String,
    col_span: usize,
) -> Element { 
    rsx! {
        div { class: "min-w-24 odd:bg-base-100 even:bg-base-200",
            grid_column: Some(format!("span {col_span} / span {col_span}")),
            div { class: "text-center text-xs",
                { date }
            }
        }
    }
}