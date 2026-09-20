use common::db::commit::Commit;
use dioxus::prelude::*;

#[component]
pub fn EditCommitMessage(
    operation: ReadSignal<String>,
    commit: ReadSignal<Commit>,
    new_message: Signal<String>,
    on_confirm: Action<(ReadSignal<String>, ReadSignal<Commit>, Signal<String>), ()>,
) -> Element {
    rsx! { 
        div { class: "flex flex-col gap-4",
            p { class: "text-xs opacity-70", "Was: \"{(&*commit.read()).message}\"" }
            textarea {
                class: "textarea textarea-bordered w-full",
                rows: "4",
                value: "{new_message.read()}",
                oninput: move |e| new_message.set(e.value()),
            }
            button {
                class: "btn btn-primary self-end",
                r#type: "button",
                disabled: new_message.read().trim().is_empty(),
                onclick: move |_| { on_confirm.call(operation, commit, new_message) },
                "Save"
            }
        }
    }
}