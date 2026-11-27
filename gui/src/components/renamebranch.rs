use common::db::branch::Branch;
use dioxus::prelude::*;

#[component]
pub fn RenameBranch(
    branch: ReadSignal<Branch>,
    on_confirm: Action<(ReadSignal<Branch>, String), ()>,
) -> Element {
    let mut new_name = use_signal(|| (&*branch.read()).name.clone());
    let trimmed_name = new_name.read().trim().to_string();
    let can_save = !trimmed_name.is_empty() && trimmed_name != (&*branch.read()).name;

    rsx! {
        form { class: "flex flex-col gap-4",
            onsubmit: move |e| {
                e.prevent_default();
                if can_save {
                    on_confirm.call(branch, trimmed_name.clone());
                }
            },
            input {
                class: "input input-bordered w-full",
                r#type: "text",
                autofocus: true,
                value: "{new_name.read()}",
                oninput: move |e| new_name.set(e.value()),
            }
            button {
                class: "btn btn-primary self-end",
                r#type: "submit",
                disabled: !can_save,
                "Save"
            }
        }
    }
}
