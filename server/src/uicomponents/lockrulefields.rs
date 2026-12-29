use std::collections::HashSet;

use common::db::{branch::BranchId, lockrule::{LockRule, LockRuleDestination, LockRuleDetails}};
use dioxus::prelude::*;

use commonui::components::icons::plus::Plus;

use crate::uicomponents::patternlist::{PatternKind, PatternList};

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

impl LockRuleDraft {
    pub fn destination_ids(&self) -> Vec<BranchId> {
        self.destinations.iter().copied().collect()
    }

    pub fn is_valid(&self) -> bool {
        !self.destinations.is_empty()
            && !self.patterns.is_empty()
            && self.patterns.iter().all(|pattern| LockRule::validate_pattern(pattern.trim()).is_ok())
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
                PatternList {
                    kind: PatternKind::LockRule,
                    patterns: draft.read().patterns.clone(),
                    onchange: move |patterns| draft.write().patterns = patterns,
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
            PatternList {
                kind: PatternKind::ExcludedBranch,
                patterns: draft.read().excluded_branches.clone(),
                onchange: move |excluded_branches| draft.write().excluded_branches = excluded_branches,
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

fn toggle(mut draft: Signal<LockRuleDraft>, branch_id: BranchId) {
    let mut draft = draft.write();
    if !draft.destinations.remove(&branch_id) {
        draft.destinations.insert(branch_id);
    }
}
