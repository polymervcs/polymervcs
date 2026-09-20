use common::db::branch::Branch;
use dioxus::prelude::*;

#[component]
pub fn RenameBranch(
    operation: ReadSignal<String>,
    branch: ReadSignal<Branch>,
    new_name: Signal<String>,
    on_confirm: Action<(ReadSignal<String>, ReadSignal<Branch>, Signal<String>), ()>,
) -> Element {
    rsx! {
        div { class: "flex flex-col gap-4",
            input {
                class: "input input-bordered w-full",
                r#type: "text",
                value: "{new_name.read()}",
                oninput: move |e| new_name.set(e.value()),
            }
            button {
                class: "btn btn-primary self-end",
                r#type: "button",
                disabled: new_name.read().trim().is_empty(),
                onclick: move |_| { on_confirm.call(operation, branch, new_name) },
                "Save"
            }
        }
    }
}
