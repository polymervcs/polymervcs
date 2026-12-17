use std::{collections::HashSet, hash::Hash};

use dioxus::{events::{onclick, oncontextmenu, onmousedown}, prelude::*};

pub struct Selection<K> {
    selected: HashSet<K>,
    anchor: Option<K>,
}

impl<K: Clone + Eq + Hash> Selection<K> {
    pub fn selected_count(&self) -> usize {
        self.selected.len()
    }

    pub fn selected_in_order(&self, keys: &[K]) -> Vec<K> {
        keys.iter().filter(|key| self.selected.contains(*key)).cloned().collect()
    }

    pub fn clear(&mut self) {
        self.selected.clear();
        self.anchor = None;
    }
}

pub fn use_selection<K: Clone + Eq + Hash + 'static>() -> Signal<Selection::<K>> {
    use_signal(|| Selection::<K> { selected: HashSet::new(), anchor: None })
}

#[component]
pub fn Select<K: Clone + Eq + Hash + 'static>(
    keys: ReadSignal<Vec<K>>,
    selection: Signal<Selection<K>>,
    children: Element,
) -> Element {
    use_effect(move || {
        let keys = keys.read();
        let has_missing = {
            let selection = selection.peek();
            selection.selected.iter().chain(&selection.anchor).any(|key| !keys.contains(key))
        };
        if has_missing {
            let mut selection = selection.write();
            selection.selected.retain(|key| keys.contains(key));
            if selection.anchor.as_ref().is_some_and(|anchor| !keys.contains(anchor)) {
                selection.anchor = None;
            }
        }
    });

    rsx! { {children} }
}

pub fn use_select_attributes<K: Clone + Eq + Hash + 'static>(
    key: K,
    keys: ReadSignal<Vec<K>>,
    mut selection: Signal<Selection<K>>,
) -> Vec<Attribute> {
    let is_selected = selection.read().selected.contains(&key);
    let context_click_key = key.clone();

    // In name order, which dioxus expects when diffing spread attributes
    vec![
        Attribute::new("aria-selected", is_selected, None, false),
        onclick(move |e: Event<MouseData>| {
            let modifiers = e.modifiers();
            // Cmd is the toggle modifier on macOS
            let ctrl = modifiers.ctrl() || modifiers.meta();
            let keys = keys.read();
            let mut selection = selection.write();
            let position = |k: &K| keys.iter().position(|key| key == k);
            // Plain clicks select just the row and ctrl-clicks toggle it. Shift-clicks select the range from the anchor,
            // added to the selection if ctrl is held too, and leave the anchor be so the next shift-click resizes the range.
            match (modifiers.shift(), selection.anchor.as_ref().and_then(position), position(&key)) {
                (true, Some(from), Some(to)) => {
                    let range = keys.iter().take(from.max(to) + 1).skip(from.min(to)).cloned();
                    if ctrl {
                        selection.selected.extend(range);
                    } else {
                        selection.selected = range.collect();
                    }
                },
                _ if ctrl => {
                    if !selection.selected.remove(&key) {
                        selection.selected.insert(key.clone());
                    }
                    selection.anchor = Some(key.clone());
                },
                _ => {
                    selection.selected = HashSet::from([key.clone()]);
                    selection.anchor = Some(key.clone());
                },
            }
        }),
        oncontextmenu(move |_: Event<MouseData>| {
            let mut selection = selection.write();
            // Right-clicking outside the selection selects just that row, so its context menu acts on the row that was clicked
            if !selection.selected.contains(&context_click_key) {
                selection.selected = HashSet::from([context_click_key.clone()]);
                selection.anchor = Some(context_click_key.clone());
            }
        }),
        // Otherwise a shift-click also selects the text between it and the last click
        onmousedown(move |e: Event<MouseData>| {
            if e.modifiers().shift() {
                e.prevent_default();
            }
        }),
    ]
}