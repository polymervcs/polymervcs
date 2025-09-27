use dioxus::prelude::*;

#[component]
pub fn branch(
    row: usize,
    column: usize,
) -> Element {
    let row = row + 1;
    let bg = if column % 2 == 0 {
        "bg-base-200"
    } else {
        "bg-base-100"
    };

    rsx! {
        div { class: bg,
            grid_column_start: column,
            grid_row_start: row,
            div { display: "flex",
                div { class: "relative h-24 pt-8 w-full flex justify-center items-center",
                    div { class: format!("bg-neutral h-1/4 w-full border-y-1 border-secondary") },
                    div { class: "absolute inset-0 flex justify-center items-center", },
                }
            }            
        },
    }
}