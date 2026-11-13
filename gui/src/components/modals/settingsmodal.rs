use common::{check_for_update, localconfig::{difftool::DiffTool, localconfig::LocalConfigStoreExt, mergetool::MergeTool}};
use dioxus::prelude::*;

use crate::{components::modals::modal::Modal, localconfig::use_local_config};

const VERSION: &str = env!("CARGO_PKG_VERSION");

#[component]
pub fn SettingsModal(onclose: Callback) -> Element {
    rsx! {
        Modal {
            onclose,
            header: rsx! {
                div { class: "flex flex-1 min-w-0 items-center gap-6 pr-4",
                    span { class: "shrink-0", "Settings" }
                    UpdateSetting {}
                }
            },
            body: rsx! {
                MergeToolSetting {}
                DiffToolSetting {}
            },
        }
    }
}

#[component]
fn MergeToolSetting() -> Element {
    let mut merge_tool = use_local_config().merge_tool();
    // Kept apart from the config so switching to another tool and back doesn't lose it
    let mut custom_exec = use_signal(|| match &*merge_tool.peek() {
        Some(MergeTool::Custom { exec }) => exec.clone(),
        _ => String::new(),
    });

    let selected = match &*merge_tool.read() {
        None => "none",
        Some(MergeTool::BeyondCompare) => "beyond_compare",
        Some(MergeTool::Meld) => "meld",
        Some(MergeTool::Custom { .. }) => "custom",
    };

    rsx! {
        fieldset { class: "fieldset",
            div { class: "flex items-center gap-4",
                label { class: "font-semibold shrink-0 w-20", r#for: "merge-tool", "Merge tool" }
                select {
                    id: "merge-tool",
                    class: "select flex-1",
                    onchange: move |e| merge_tool.set(match e.value().as_str() {
                        "beyond_compare" => Some(MergeTool::BeyondCompare),
                        "meld" => Some(MergeTool::Meld),
                        "custom" => Some(MergeTool::Custom { exec: custom_exec.cloned() }),
                        _ => None,
                    }),
                    option { value: "none", selected: selected == "none", "None" }
                    option { value: "beyond_compare", selected: selected == "beyond_compare", "Beyond Compare" }
                    option { value: "meld", selected: selected == "meld", "Meld" }
                    option { value: "custom", selected: selected == "custom", "Custom" }
                }
            }
            if selected == "custom" {
                input {
                    class: "input w-full font-mono",
                    r#type: "text",
                    aria_label: "Merge tool command",
                    placeholder: r#"meld "$WORKSPACE" "$ANCESTOR" "$INCOMING" --output "$MERGED""#,
                    value: "{custom_exec}",
                    oninput: move |e| custom_exec.set(e.value()),
                    // Saved once the command's done rather than on every key, since each save rewrites the config file
                    onchange: move |_| merge_tool.set(Some(MergeTool::Custom { exec: custom_exec.cloned() })),
                }
                p { class: "label whitespace-normal",
                    "Split into arguments like a shell command, with $WORKSPACE, $ANCESTOR, $INCOMING and $MERGED replaced by the paths of the files to merge. The merge counts once $MERGED is saved."
                }
            }
        }
    }
}

#[component]
fn DiffToolSetting() -> Element {
    let mut diff_tool = use_local_config().diff_tool();
    let mut custom_exec = use_signal(|| match &*diff_tool.peek() {
        Some(DiffTool::Custom { exec }) => exec.clone(),
        _ => String::new(),
    });

    let selected = match &*diff_tool.read() {
        None => "none",
        Some(DiffTool::BeyondCompare) => "beyond_compare",
        Some(DiffTool::Meld) => "meld",
        Some(DiffTool::Custom { .. }) => "custom",
    };

    rsx! {
        fieldset { class: "fieldset",
            div { class: "flex items-center gap-4",
                label { class: "font-semibold shrink-0 w-20", r#for: "diff-tool", "Diff Tool" }
                select {
                    id: "diff-tool",
                    class: "select flex-1",
                    onchange: move |e| diff_tool.set(match e.value().as_str() {
                        "beyond_compare" => Some(DiffTool::BeyondCompare),
                        "meld" => Some(DiffTool::Meld),
                        "custom" => Some(DiffTool::Custom { exec: custom_exec.cloned() }),
                        _ => None,
                    }),
                    option { value: "none", selected: selected == "none", "None" }
                    option { value: "beyond_compare", selected: selected == "beyond_compare", "Beyond Compare" }
                    option { value: "meld", selected: selected == "meld", "Meld" }
                    option { value: "custom", selected: selected == "custom", "Custom" }
                }
            }
            if selected == "custom" {
                input {
                    class: "input w-full font-mono",
                    r#type: "text",
                    aria_label: "Diff tool command",
                    placeholder: r#"meld "$OLD" "$NEW""#,
                    value: "{custom_exec}",
                    oninput: move |e| custom_exec.set(e.value()),
                    // Saved once the command's done rather than on every key, since each save rewrites the config file
                    onchange: move |_| diff_tool.set(Some(DiffTool::Custom { exec: custom_exec.cloned() })),
                }
                p { class: "label whitespace-normal",
                    "Split into arguments like a shell command, with $OLD and $NEW replaced by the paths of the files to compare."
                }
            }
        }
    }
}


#[component]
fn UpdateSetting() -> Element {
    let mut check = use_action(move || async move { check_for_update().await });

    rsx! {
        div { class: "flex flex-1 min-w-0 items-center gap-4 text-sm",
            button {
                class: "btn btn-sm",
                r#type: "button",
                disabled: check.pending(),
                onclick: move |_| { check.call(); },
                "Check for update"
            }
            span { class: "shrink-0 opacity-70", "v{VERSION}" }
            match check.value() {
                _ if check.pending() => rsx! { span { class: "loading loading-xs loading-spinner text-primary" } },
                None => rsx! {},
                Some(Err(err)) => rsx! { span { class: "min-w-0 text-error break-words", "{err}" } },
                Some(Ok(latest)) => match &*latest.read() {
                    Some(latest) => rsx! { span { class: "text-success", "v{latest} is available" } },
                    None => rsx! { span { class: "opacity-70", "Up to date" } },
                },
            }
        }
    }
}
