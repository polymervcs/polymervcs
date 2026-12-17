use std::collections::HashSet;

use common::db::{branch::BranchId, lockrule::{LockRule, LockRuleDestination, LockRuleDetails}};
use dioxus::prelude::*;

use commonui::components::icons::{pencil::Pencil, plus::Plus, trash::Trash};

// Every engine imports the formats in these category presets, so they're kept out of the engine presets

const IMAGE_RULES: &[&str] = &[
    // Image formats
    "*.png", "*.jpg", "*.jpeg", "*.gif", "*.bmp", "*.tga", "*.tif", "*.tiff", "*.webp", "*.avif", "*.heic",
    "*.exr", "*.hdr", "*.dds", "*.ktx", "*.ktx2", "*.svg", "*.eps", "*.ico", "*.icns", "*.pcx", "*.exif",
    // Photoshop, Illustrator, GIMP, Krita, Affinity, Clip Studio Paint, Procreate, Paint.NET and Aseprite projects
    "*.psd", "*.psb", "*.ai", "*.xcf", "*.kra", "*.afphoto", "*.afdesign", "*.clip", "*.procreate", "*.pdn",
    "*.ase", "*.aseprite",
    // Substance Designer and Painter projects
    "*.sbs", "*.sbsar", "*.spp",
];

const MODEL_RULES: &[&str] = &[
    // Interchange formats
    "*.fbx", "*.obj", "*.dae", "*.3ds", "*.glb", "*.gltf", "*.usd", "*.usda", "*.usdc", "*.usdz", "*.abc",
    "*.stl", "*.ply",
    // Blender, 3ds Max, Maya, Cinema 4D, Houdini and ZBrush scenes
    "*.blend", "*.max", "*.ma", "*.mb", "*.c4d", "*.hip", "*.hiplc", "*.hipnc", "*.ztl", "*.zpr",
    // Motion capture
    "*.bvh",
];

const AUDIO_RULES: &[&str] = &[
    // Audio formats, including MIDI, SoundFonts and tracker modules
    "*.wav", "*.mp3", "*.ogg", "*.flac", "*.aif", "*.aiff", "*.m4a", "*.aac", "*.opus", "*.wma", "*.mid", "*.midi",
    "*.sf2", "*.it", "*.xm", "*.mod", "*.s3m",
    // Ableton Live, FL Studio, Reaper, Pro Tools, Cubase, Studio One, Bitwig, Reason and Audacity projects
    "*.als", "*.flp", "*.rpp", "*.ptx", "*.cpr", "*.song", "*.bwproject", "*.reason", "*.aup3",
    // Logic Pro and GarageBand projects, which are folders
    "*.logicx", "*.band",
    // FMOD and Wwise projects and banks
    "*.fspro", "*.bank", "*.wproj", "*.wwu", "*.bnk", "*.wem",
];

const VIDEO_RULES: &[&str] = &[
    // Video formats, including Bink
    "*.mp4", "*.mov", "*.webm", "*.avi", "*.mkv", "*.m4v", "*.wmv", "*.mpg", "*.mpeg", "*.ogv", "*.bik", "*.bk2",
    // Premiere Pro, After Effects, DaVinci Resolve, Vegas and Kdenlive projects
    "*.prproj", "*.aep", "*.drp", "*.veg", "*.kdenlive",
    // Final Cut Pro libraries, which are folders
    "*.fcpbundle",
];

const FONT_RULES: &[&str] = &[
    // Font formats, including BMFont bitmap fonts
    "*.ttf", "*.otf", "*.ttc", "*.woff", "*.woff2", "*.fnt",
    // Glyphs, FontForge and FontLab projects
    "*.glyphs", "*.sfd", "*.vfc", "*.vfj",
    // Glyphs packages and Unified Font Objects, which are folders
    "*.glyphspackage", "*.ufo",
];

const UNITY_RULES: &[&str] = &[
    // Unity's own assets, which it serializes as YAML that merges poorly or as binary
    "*.unity", "*.prefab", "*.asset", "*.mat", "*.controller", "*.overrideController", "*.anim", "*.mask",
    "*.playable", "*.mixer", "*.lighting", "*.terrainlayer", "*.brush", "*.renderTexture", "*.cubemap", "*.flare",
    "*.physicMaterial", "*.physicsMaterial2D", "*.spriteatlas", "*.spriteatlasv2", "*.shadergraph",
    "*.shadersubgraph", "*.shader", "*.vfx", "*.unitypackage",
];

const UNREAL_RULES: &[&str] = &[
    // Every asset and level, including World Partition's one file per actor files
    "*.uasset", "*.umap",
];

const GODOT_RULES: &[&str] = &[
    // Godot's binary scenes, resources and bakes, leaving out the text .tscn and .tres since those can be merged
    "*.scn", "*.res", "*.lmbake", "*.occ", "*.mesh",
];

const RULE_PRESETS: &[(&str, &[&str])] = &[
    ("3D", MODEL_RULES),
    ("Images", IMAGE_RULES),
    ("Audio", AUDIO_RULES),
    ("Video", VIDEO_RULES),
    ("Fonts", FONT_RULES),
    ("Unity", UNITY_RULES),
    ("Unreal", UNREAL_RULES),
    ("Godot", GODOT_RULES),
];

#[derive(Clone, PartialEq, Default)]
pub struct LockRuleDraft {
    pub destinations: HashSet<BranchId>,
    pub patterns: Vec<String>,
    pub excluded_branches: Vec<String>,
}

#[derive(Clone, Copy, PartialEq)]
pub enum PatternList {
    Patterns,
    ExcludedBranches,
}

impl LockRuleDraft {
    pub fn destination_ids(&self) -> Vec<BranchId> {
        self.destinations.iter().copied().collect()
    }

    pub fn is_valid(&self) -> bool {
        !self.destinations.is_empty()
            && !self.patterns.is_empty()
            && self.patterns.iter().all(|pattern| LockRule::validate_pattern(pattern.trim()).is_ok())
    }

    pub fn patterns(&self, list: PatternList) -> &Vec<String> {
        match list {
            PatternList::Patterns => &self.patterns,
            PatternList::ExcludedBranches => &self.excluded_branches,
        }
    }

    pub fn patterns_mut(&mut self, list: PatternList) -> &mut Vec<String> {
        match list {
            PatternList::Patterns => &mut self.patterns,
            PatternList::ExcludedBranches => &mut self.excluded_branches,
        }
    }

    pub fn check_pattern(&self, list: PatternList, pattern: &str, replacing: Option<usize>) -> Result<String, &'static str> {
        let pattern = pattern.trim();
        match list {
            PatternList::Patterns => LockRule::validate_pattern(pattern)?,
            PatternList::ExcludedBranches => LockRule::validate_excluded_branch(pattern)?,
        }
        if self.patterns(list).iter().enumerate().any(|(index, existing)| Some(index) != replacing && existing == pattern) {
            return Err("That's already in the list");
        }
        Ok(pattern.to_owned())
    }

    pub fn add_patterns(&mut self, patterns: &[&str]) {
        self.patterns.extend(patterns.iter().map(|pattern| pattern.to_string()));
        self.sort_patterns();
    }

    // Alphabetical, except "!" patterns go last so they still win over the patterns they make exceptions to
    pub fn sort_patterns(&mut self) {
        self.patterns.sort_by(|a, b| a.starts_with('!').cmp(&b.starts_with('!'))
            .then_with(|| a.to_lowercase().cmp(&b.to_lowercase()))
            .then_with(|| a.cmp(b)));
        self.patterns.dedup();
    }
}

impl From<&LockRuleDetails> for LockRuleDraft {
    fn from(lock_rule: &LockRuleDetails) -> Self {
        Self {
            destinations: lock_rule.destinations.iter().map(|destination| destination.branch_id).collect(),
            patterns: vec![lock_rule.pattern.clone()],
            excluded_branches: lock_rule.excluded_branches.clone(),
        }
    }
}

#[component]
pub fn LockRuleFields(draft: Signal<LockRuleDraft>, branches: Vec<LockRuleDestination>, disabled: bool, single_pattern: bool) -> Element {
    rsx! {
        if single_pattern {
            fieldset {
                class: "fieldset",
                legend {
                    class: "fieldset-legend",
                    "File pattern"
                }
                PatternInput {
                    draft,
                    disabled,
                }
                p {
                    class: "label whitespace-normal",
                    "A file or folder, e.g. *.png or **/Library/*.prefs. A pattern starting with ! never locks, and later rules win."
                }
            }
        } else {
            fieldset {
                class: "fieldset",
                legend {
                    class: "fieldset-legend",
                    "File patterns"
                    button {
                        class: "btn btn-ghost btn-xs",
                        r#type: "button",
                        disabled: disabled || draft.read().patterns.len() < 2,
                        onclick: move |_| draft.write().sort_patterns(),
                        "Sort"
                    }
                }
                PatternField {
                    draft,
                    list: PatternList::Patterns,
                    placeholder: "*.png",
                    label: "New file or folder pattern",
                    disabled,
                }
                p {
                    class: "label whitespace-normal",
                    "Each pattern becomes its own lock rule with the branches below, e.g. *.png or **/Library/*.prefs. Later rules win, and a pattern starting with ! never locks, so sorting keeps those last."
                }
                div {
                    class: "flex flex-wrap gap-2",
                    for (label, patterns) in RULE_PRESETS {
                        button {
                            key: "{label}",
                            class: "btn btn-sm",
                            r#type: "button",
                            title: "Add {label} patterns",
                            "aria-label": "Add {label} patterns",
                            disabled: disabled,
                            onclick: move |_| draft.write().add_patterns(patterns),
                            Plus {
                                class: "h-[1em]",
                            }
                            "{label}"
                        }
                    }
                }
            }
        }
        fieldset {
            class: "fieldset",
            legend {
                class: "fieldset-legend",
                "Destination branches"
            }
            div {
                class: "flex flex-col gap-2 max-h-48 overflow-y-auto",
                for branch in branches {
                    label {
                        key: "{branch.branch_id}",
                        class: "label gap-2",
                        input {
                            class: "checkbox checkbox-sm",
                            r#type: "checkbox",
                            disabled: disabled,
                            checked: draft.read().destinations.contains(&branch.branch_id),
                            onchange: {
                                let branch_id = branch.branch_id;
                                move |_| toggle(draft, branch_id)
                            },
                        }
                        span {
                            class: "font-mono text-base-content",
                            "{branch.full_branch_name}"
                        }
                    }
                }
            }
        }
        fieldset {
            class: "fieldset",
            legend {
                class: "fieldset-legend",
                "Excluded branches"
            }
            PatternField {
                draft,
                list: PatternList::ExcludedBranches,
                placeholder: "main/experiments/*",
                label: "New excluded branch",
                disabled,
            }
            p {
                class: "label whitespace-normal",
                "Optional. Full branch names or wildcards, e.g. main/experiment or */art-concepts/*."
            }
        }
    }
}

#[component]
fn PatternInput(draft: Signal<LockRuleDraft>, disabled: bool) -> Element {
    let pattern = draft.read().patterns.concat();
    let error = LockRule::validate_pattern(pattern.trim()).err();

    rsx! {
        input {
            class: if error.is_some() { "input input-error w-full font-mono" } else { "input w-full font-mono" },
            r#type: "text",
            placeholder: "*.png",
            "aria-label": "File or folder pattern",
            disabled: disabled,
            value: "{pattern}",
            oninput: move |e| draft.write().patterns = vec![e.value()],
        }
        if let Some(reason) = error {
            p {
                class: "label text-error whitespace-normal",
                "{reason}"
            }
        }
    }
}

#[component]
fn PatternField(draft: Signal<LockRuleDraft>, list: PatternList, placeholder: &'static str, label: &'static str, disabled: bool) -> Element {
    let mut new_pattern = use_signal(String::new);
    let new_pattern_error = use_memo(move || match new_pattern.read().trim().is_empty() {
        true => None,
        false => draft.read().check_pattern(list, &new_pattern.read(), None).err(),
    });

    let mut add_pattern = move || {
        let checked = draft.read().check_pattern(list, &new_pattern.read(), None);
        let Ok(pattern) = checked else { return; };
        draft.write().patterns_mut(list).push(pattern);
        new_pattern.set(String::new());
    };

    rsx! {
        if !draft.read().patterns(list).is_empty() {
            ol {
                class: "flex flex-col gap-1 max-h-60 overflow-y-auto",
                for (index, pattern) in draft.read().patterns(list).iter().enumerate() {
                    PatternRow {
                        key: "{pattern}",
                        draft,
                        list,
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
                // Enter adds the pattern instead of submitting the lock rule's form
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
fn PatternRow(draft: Signal<LockRuleDraft>, list: PatternList, index: usize, pattern: String, disabled: bool) -> Element {
    let mut editing = use_signal(|| Option::<String>::None);
    let edit_error = editing.read().as_ref().and_then(|edited| draft.read().check_pattern(list, edited, Some(index)).err());

    let mut save = move || {
        let Some(edited) = editing.cloned() else { return; };
        let checked = draft.read().check_pattern(list, &edited, Some(index));
        let Ok(pattern) = checked else { return; };
        if let Some(slot) = draft.write().patterns_mut(list).get_mut(index) {
            *slot = pattern;
        }
        editing.set(None);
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
                        draft.write().patterns_mut(list).remove(index);
                    },
                    Trash { class: "h-[1.25em]" }
                }
            }
        }
    }
}

fn toggle(mut draft: Signal<LockRuleDraft>, branch_id: BranchId) {
    let mut draft = draft.write();
    if !draft.destinations.remove(&branch_id) {
        draft.destinations.insert(branch_id);
    }
}
