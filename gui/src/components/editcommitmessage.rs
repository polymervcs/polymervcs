use common::db::commit::Commit;
use dioxus::prelude::*;

#[component]
pub fn EditCommitMessage(
    commit: ReadSignal<Commit>,
    on_confirm: Action<(ReadSignal<Commit>, String), ()>,
) -> Element {
    let mut new_message = use_signal(String::new);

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
                onclick: move |_| { on_confirm.call(commit, new_message.cloned()) },
                "Save"
            }
        }
    }
}