use dioxus::prelude::*;

#[component]
pub fn RenameWorkspace(
    name: String,
    on_confirm: Action<(String,), ()>,
) -> Element {
    let mut new_name = use_signal(|| name.clone());
    let trimmed_name = new_name.read().trim().to_string();
    let can_save = !trimmed_name.is_empty() && trimmed_name != name;

    rsx! {
        form { class: "flex flex-col gap-4",
            onsubmit: move |e| {
                e.prevent_default();
                if can_save {
                    on_confirm.call(trimmed_name.clone());
                }
            },
            input {
                class: "input input-bordered w-full",
                r#type: "text",
                autofocus: true,
                value: "{new_name.read()}",
                oninput: move |e| new_name.set(e.value()),
            }
            p { class: "text-sm opacity-70",
                "The workspace's folder keeps its name."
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
