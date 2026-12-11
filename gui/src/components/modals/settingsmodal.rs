use common::{check_for_update, localconfig::{difftool::DiffTool, localconfig::LocalConfigStoreExt, mergetool::MergeTool}};
use std::time::Duration;

use dioxus::prelude::*;
use tracing::Level;

use crate::{components::modals::modal::Modal, localconfig::use_local_config, logs};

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
                LogsSetting {}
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

/// Keeps the log view scrolled to the bottom as lines arrive, until it's scrolled up, and again once it's scrolled
/// back down. Done in the page, since it has to follow every change Dioxus makes to the lines.
const LOG_AUTOSCROLL_JS: &str = r#"
const el = document.getElementById("settings-log-lines");
if (el && !el.dataset.autoscroll) {
    el.dataset.autoscroll = "1";
    let stick = true;
    el.addEventListener("scroll", () => { stick = el.scrollHeight - el.scrollTop - el.clientHeight < 8; });
    new MutationObserver(() => { if (stick) el.scrollTop = el.scrollHeight; })
        .observe(el, { childList: true, subtree: true, characterData: true });
    el.scrollTop = el.scrollHeight;
}
"#;

const LEVELS: [Level; 5] = [Level::TRACE, Level::DEBUG, Level::INFO, Level::WARN, Level::ERROR];

fn level_color(level: Level) -> &'static str {
    match level {
        Level::ERROR => "var(--color-error)",
        Level::WARN => "var(--color-warning)",
        Level::INFO => "var(--color-info)",
        Level::DEBUG => "var(--color-success)",
        Level::TRACE => "var(--color-base-content)",
    }
}

#[component]
fn LogsSetting() -> Element {
    let mut lines = use_signal(logs::lines);
    // The least severe level shown. Tracing orders levels from ERROR, the least, up to TRACE.
    let mut min_level = use_signal(|| Level::TRACE);

    use_future(move || async move {
        let mut changed = logs::subscribe();
        // Lines may have come between the signal's first read and subscribing
        lines.set(logs::lines());
        while changed.changed().await.is_ok() {
            lines.set(logs::lines());
            // Lines that come in a burst are shown together, rather than each costing a render
            tokio::time::sleep(Duration::from_millis(100)).await;
        }
    });

    let lines = lines.read();
    let shown = lines.iter().filter(|line| line.level <= min_level()).collect::<Vec<_>>();

    rsx! {
        fieldset { class: "fieldset",
            div { class: "flex items-center gap-4",
                label { class: "font-semibold shrink-0 w-20", r#for: "log-level", "Logs" }
                select {
                    id: "log-level",
                    class: "select flex-1",
                    onchange: move |e| if let Some(level) = LEVELS.into_iter().find(|level| level.as_str() == e.value()) {
                        min_level.set(level);
                    },
                    for level in LEVELS {
                        option { value: level.as_str(), selected: level == min_level(), "{level} and up" }
                    }
                }
                button {
                    class: "btn",
                    r#type: "button",
                    onclick: move |_| logs::clear(),
                    "Clear"
                }
            }
            div {
                id: "settings-log-lines",
                class: "overflow-y-auto font-mono text-xs bg-base-200 rounded-box p-2",
                style: "height: 40vh",
                role: "log",
                aria_label: "Log lines",
                onmounted: move |_| { document::eval(LOG_AUTOSCROLL_JS); },
                if shown.is_empty() {
                    p { class: "opacity-60", "No log lines yet" }
                }
                {shown.into_iter().map(|line| {
                    let full_time = line.time.strftime("%Y-%m-%d %H:%M:%S%.3f %Z").to_string();
                    let time = line.time.strftime("%H:%M:%S%.3f").to_string();
                    let level = format!("{:<5}", line.level.as_str());
                    rsx! {
                        div { key: "{line.id}", class: "whitespace-pre-wrap break-all",
                            span { class: "opacity-60", title: "{full_time}", "{time} " }
                            span { style: "color: {level_color(line.level)}", "{level} " }
                            span { class: "opacity-60", "{line.target}: " }
                            "{line.message}"
                        }
                    }
                })}
            }
            p { class: "label whitespace-normal",
                "The last {logs::CAPACITY} lines, with every level from PolymerVCS and the levels RUST_LOG sets (INFO and up by default) from the libraries it uses."
            }
        }
    }
}
