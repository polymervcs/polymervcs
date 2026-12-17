use common::localconfig::localconfig::{LocalConfig, LocalConfigStoreExt};
use dioxus::prelude::*;

use crate::localconfig::use_local_config;

const MIN_COLUMN_WIDTH: f64 = 32.0;

#[derive(Clone, Copy, PartialEq)]
struct Drag {
    index: usize,
    start_x: f64,
    start_width: f64,
}

#[derive(Clone, Copy, PartialEq)]
pub struct ColumnWidths {
    key: &'static str,
    widths: Signal<Vec<f64>>,
    drag: Signal<Option<Drag>>,
    local_config: Store<LocalConfig>,
}

pub fn use_column_widths(key: &'static str, default_widths: impl FnOnce() -> Vec<f64>) -> ColumnWidths {
    let local_config = use_local_config();
    let widths = use_signal(|| {
        let default_widths = default_widths();
        match local_config.column_widths().peek().get(key) {
            // Saved widths from before a column was added or removed don't line up with the columns any more
            Some(saved_widths) if saved_widths.len() == default_widths.len() => saved_widths.clone(),
            _ => default_widths,
        }
    });

    ColumnWidths {
        key,
        widths,
        drag: use_signal(|| None),
        local_config,
    }
}

#[component]
pub fn ResizableTable(columns: ColumnWidths, class: String, children: Element) -> Element {
    fn end_drag(columns: &mut ColumnWidths) {
        columns.drag.set(None);
        columns.local_config.column_widths().write().insert(columns.key.to_string(), columns.widths.cloned());
    }
    
    let ColumnWidths { mut widths, drag, .. } = columns;
    let total_width: f64 = widths.read().iter().sum();

    rsx! {
        table { class: "table-fixed {class}", style: "width: max(100%, {total_width}px)",
            colgroup {
                for width in widths.read().iter() {
                    col { style: "width: {width}px" }
                }
                col {}
            }
            {children}
        }

        if drag.read().is_some() {
            div {
                class: "fixed inset-0 z-50 cursor-col-resize select-none",
                onmousemove: move |e| {
                    let Some(Drag { index, start_x, start_width }) = *drag.peek() else { return; };
                    // The button was released outside the window, where the overlay couldn't see it
                    if e.held_buttons().is_empty() {
                        end_drag(&mut columns);
                        return;
                    }
                    let width = (start_width + e.client_coordinates().x - start_x).max(MIN_COLUMN_WIDTH);
                    if let Some(column_width) = widths.write().get_mut(index) {
                        *column_width = width;
                    }
                },
                onmouseup: move |_| end_drag(&mut columns),
            }
        }
    }
}

#[component]
pub fn ResizableHeader(columns: ColumnWidths, index: usize, class: String, children: Element) -> Element {
    let ColumnWidths { widths, mut drag, .. } = columns;

    let handle_bg_class = if drag.read().is_some_and(|drag| drag.index == index) {
        "bg-primary/50"
    } else {
        "hover:bg-primary/50"
    };

    rsx! {
        th { class: "relative truncate {class}",
            {children}
            div {
                class: "absolute top-0 right-0 h-full w-1.5 py-1.5 flex justify-center cursor-col-resize {handle_bg_class}",
                onmousedown: move |e| {
                    e.prevent_default();
                    e.stop_propagation();
                    let Some(&start_width) = widths.peek().get(index) else { return; };
                    drag.set(Some(Drag {
                        index,
                        start_x: e.client_coordinates().x,
                        start_width,
                    }));
                },
                div { class: "w-px h-full bg-base-content/25" }
            }
        }
    }
}
