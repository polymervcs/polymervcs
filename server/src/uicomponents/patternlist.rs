use common::{auth::webhooksettings::WebhookSettings, db::lockrule::LockRule};
use dioxus::prelude::*;

use commonui::components::icons::{pencil::Pencil, plus::Plus, trash::Trash};

#[derive(Clone, Copy, PartialEq)]
pub enum PatternKind {
    LockRule,
    ExcludedBranch,
    WebhookBranch,
}

impl PatternKind {
    fn validate(self, pattern: &str) -> Result<(), &'static str> {
        match self {
            Self::LockRule => LockRule::validate_pattern(pattern),
            Self::ExcludedBranch => LockRule::validate_excluded_branch(pattern),
            Self::WebhookBranch => WebhookSettings::validate_branch_pattern(pattern),
        }
    }

    fn check(self, patterns: &[String], pattern: &str, replacing: Option<usize>) -> Result<String, &'static str> {
        let pattern = pattern.trim();
        self.validate(pattern)?;
        if patterns.iter().enumerate().any(|(index, existing)| Some(index) != replacing && existing == pattern) {
            return Err("That's already in the list");
        }
        Ok(pattern.to_owned())
    }
}

#[component]
pub fn PatternList(kind: PatternKind, patterns: ReadSignal<Vec<String>>, onchange: EventHandler<Vec<String>>, placeholder: &'static str, label: &'static str, disabled: bool) -> Element {
    let mut new_pattern = use_signal(String::new);
    let new_pattern_error = use_memo(move || match new_pattern.read().trim().is_empty() {
        true => None,
        false => kind.check(&patterns.read(), &new_pattern.read(), None).err(),
    });

    let mut add_pattern = move || {
        let mut patterns = patterns.cloned();
        let Ok(pattern) = kind.check(&patterns, &new_pattern.read(), None) else { return; };
        patterns.push(pattern);
        onchange.call(patterns);
        new_pattern.set(String::new());
    };

    rsx! {
        if !patterns.read().is_empty() {
            ol {
                class: "flex flex-col gap-1 max-h-60 overflow-y-auto",
                for (index, pattern) in patterns.read().iter().enumerate() {
                    PatternRow {
                        key: "{pattern}",
                        kind,
                        patterns,
                        onchange,
                        index,
                        pattern: pattern.clone(),
                        disabled,
                    }
                }
            }
        }
        div {
            class: "flex gap-2",
            input {
                class: if new_pattern_error.read().is_some() { "input input-error w-full font-mono" } else { "input w-full font-mono" },
                r#type: "text",
                placeholder: placeholder,
                "aria-label": label,
                disabled: disabled,
                value: "{new_pattern}",
                oninput: move |e| new_pattern.set(e.value()),
                // Enter adds the pattern instead of submitting the form it's in
                onkeydown: move |e| {
                    if e.key() == Key::Enter {
                        e.prevent_default();
                        add_pattern();
                    }
                },
            }
            button {
                class: "btn",
                r#type: "button",
                disabled: disabled || new_pattern.read().trim().is_empty() || new_pattern_error.read().is_some(),
                onclick: move |_| add_pattern(),
                Plus {
                    class: "h-[1em]",
                }
                "Add"
            }
        }
        if let Some(reason) = &*new_pattern_error.read() {
            p {
                class: "label text-error whitespace-normal",
                "{reason}"
            }
        }
    }
}

#[component]
fn PatternRow(kind: PatternKind, patterns: ReadSignal<Vec<String>>, onchange: EventHandler<Vec<String>>, index: usize, pattern: String, disabled: bool) -> Element {
    let mut editing = use_signal(|| Option::<String>::None);
    let edit_error = editing.read().as_ref().and_then(|edited| kind.check(&patterns.read(), edited, Some(index)).err());

    let mut save = move || {
        let Some(edited) = editing.cloned() else { return; };
        let mut patterns = patterns.cloned();
        let Ok(pattern) = kind.check(&patterns, &edited, Some(index)) else { return; };
        if let Some(slot) = patterns.get_mut(index) {
            *slot = pattern;
        }
        editing.set(None);
        onchange.call(patterns);
    };

    rsx! {
        li {
            class: "flex items-start gap-1",
            if let Some(edited) = &*editing.read() {
                div {
                    class: "flex-1 flex flex-col gap-1",
                    input {
                        class: if edit_error.is_some() { "input input-sm input-error w-full font-mono" } else { "input input-sm w-full font-mono" },
                        r#type: "text",
                        "aria-label": "Edit {pattern}",
                        autofocus: true,
                        value: "{edited}",
                        oninput: move |e| editing.set(Some(e.value())),
                        onkeydown: move |e| {
                            match e.key() {
                                Key::Enter => {
                                    e.prevent_default();
                                    save();
                                },
                                Key::Escape => editing.set(None),
                                _ => {},
                            }
                        },
                    }
                    if let Some(reason) = edit_error {
                        span {
                            class: "text-error text-xs",
                            "{reason}"
                        }
                    }
                }
                button {
                    class: "btn btn-sm",
                    r#type: "button",
                    disabled: edit_error.is_some(),
                    onclick: move |_| save(),
                    "Save"
                }
                button {
                    class: "btn btn-ghost btn-sm",
                    r#type: "button",
                    onclick: move |_| editing.set(None),
                    "Cancel"
                }
            } else {
                code {
                    class: "flex-1 font-mono break-all py-1",
                    "{pattern}"
                }
                button {
                    class: "btn btn-ghost btn-xs",
                    r#type: "button",
                    title: "Edit",
                    "aria-label": "Edit {pattern}",
                    disabled: disabled,
                    onclick: {
                        let pattern = pattern.clone();
                        move |_| editing.set(Some(pattern.clone()))
                    },
                    Pencil { class: "h-[1.25em]" }
                }
                button {
                    class: "btn btn-ghost btn-xs text-error",
                    r#type: "button",
                    title: "Delete",
                    "aria-label": "Delete {pattern}",
                    disabled: disabled,
                    onclick: move |_| {
                        let mut patterns = patterns.cloned();
                        patterns.remove(index);
                        onchange.call(patterns);
                    },
                    Trash { class: "h-[1.25em]" }
                }
            }
        }
    }
}
