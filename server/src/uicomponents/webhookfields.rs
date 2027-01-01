use common::auth::{eventtype::EventType, validation::webhookurl::WebhookUrl, webhooksettings::WebhookSettings};
use dioxus::prelude::*;
use enum_iterator::all;

use crate::uicomponents::patternlist::{PatternKind, PatternList};

pub fn new_webhook_settings() -> WebhookSettings {
    WebhookSettings { name: String::new(), url: String::new(), event_types: vec![], branch_patterns: vec![], enabled: true }
}

/// Whether the server could accept `settings`. It can still refuse them, such as for a name that's taken.
pub fn is_valid(settings: &WebhookSettings) -> bool {
    WebhookSettings::validate_name(&settings.name).is_ok()
        && WebhookUrl::try_new(settings.url.clone()).is_ok()
        && WebhookSettings::validate_event_types(&settings.event_types).is_ok()
}

pub fn event_type_name(event_type: EventType) -> &'static str {
    match event_type {
        EventType::CommitCreated => "Commit created",
        EventType::CommitMessageEdited => "Commit message edited",
        EventType::CommitDeleted => "Commit deleted",
        EventType::BranchCreated => "Branch created",
        EventType::BranchRenamed => "Branch renamed",
        EventType::BranchDeleted => "Branch deleted",
        EventType::LockAcquired => "Files locked",
        EventType::LockRetained => "Locks retained",
        EventType::LockReleased => "Locks released",
        EventType::LockRuleCreated => "Lock rule created",
        EventType::LockRuleUpdated => "Lock rule updated",
        EventType::LockRuleDeleted => "Lock rule deleted",
        EventType::UserInvited => "User invited",
        EventType::UserJoined => "User joined",
        EventType::UserDeleted => "User deleted",
        EventType::UserRoleChanged => "User role changed",
        EventType::UserPasswordReset => "User password reset",
        EventType::RoleCreated => "Role created",
        EventType::RoleRenamed => "Role renamed",
        EventType::RolePermissionsChanged => "Role permissions changed",
        EventType::RoleDeleted => "Role deleted",
        EventType::AccessDenied => "Access denied",
        EventType::ServiceUserCreated => "Service user created",
        EventType::ServiceUserRoleChanged => "Service user role changed",
        EventType::ServiceUserDeleted => "Service user deleted",
        EventType::ServiceTokenCreated => "Service token created",
        EventType::ServiceTokenRevoked => "Service token revoked",
    }
}

#[component]
pub fn WebhookFields(settings: Signal<WebhookSettings>, disabled: bool) -> Element {
    // An empty field isn't shown as a mistake, as it may just not be filled in yet
    let name_error = use_memo(move || match settings.read().name.is_empty() {
        true => None,
        false => WebhookSettings::validate_name(&settings.read().name).err(),
    });
    let url_error = use_memo(move || match settings.read().url.is_empty() {
        true => None,
        false => WebhookUrl::try_new(settings.read().url.clone()).err().map(|err| err.to_string()),
    });

    rsx! {
        fieldset {
            class: "fieldset",
            legend {
                class: "fieldset-legend",
                "Name"
            }
            input {
                class: if name_error.read().is_some() { "input input-error w-full" } else { "input w-full" },
                r#type: "text",
                placeholder: "Build server",
                "aria-label": "Name",
                disabled: disabled,
                value: "{settings.read().name}",
                oninput: move |e| settings.write().name = e.value(),
            }
            if let Some(reason) = &*name_error.read() {
                p {
                    class: "label text-error whitespace-normal",
                    "{reason}"
                }
            }
        }
        fieldset {
            class: "fieldset",
            legend {
                class: "fieldset-legend",
                "Address"
            }
            input {
                class: if url_error.read().is_some() { "input input-error w-full font-mono" } else { "input w-full font-mono" },
                r#type: "text",
                placeholder: "https://ci.example.com/hook",
                "aria-label": "Address",
                disabled: disabled,
                value: "{settings.read().url}",
                oninput: move |e| settings.write().url = e.value(),
            }
            if let Some(reason) = &*url_error.read() {
                p {
                    class: "label text-error whitespace-normal",
                    "{reason}"
                }
            }
            p {
                class: "label whitespace-normal",
                "Each event is sent here as JSON, in a POST request."
            }
        }
        fieldset {
            class: "fieldset",
            legend {
                class: "fieldset-legend",
                "Events"
            }
            div {
                class: "flex flex-col gap-2",
                for event_type in all::<EventType>() {
                    label {
                        key: "{event_type}",
                        class: "label gap-2",
                        input {
                            class: "checkbox checkbox-sm",
                            r#type: "checkbox",
                            disabled: disabled,
                            checked: settings.read().event_types.contains(&event_type),
                            onchange: move |_| toggle(settings, event_type),
                        }
                        span {
                            class: "text-base-content",
                            "{event_type_name(event_type)}"
                        }
                    }
                }
            }
        }
        fieldset {
            class: "fieldset",
            legend {
                class: "fieldset-legend",
                "Branches"
            }
            PatternList {
                kind: PatternKind::WebhookBranch,
                patterns: settings.read().branch_patterns.clone(),
                onchange: move |branch_patterns| settings.write().branch_patterns = branch_patterns,
                placeholder: "main/releases/*",
                label: "New branch",
                disabled,
            }
            p {
                class: "label whitespace-normal",
                "Optional. Only events on these branches are sent, or on every branch if there are none. Full branch names or wildcards, e.g. main or main/releases/*."
            }
        }
        fieldset {
            class: "fieldset",
            label {
                class: "label gap-2",
                input {
                    class: "checkbox checkbox-sm",
                    r#type: "checkbox",
                    disabled: disabled,
                    checked: settings.read().enabled,
                    onchange: move |e| settings.write().enabled = e.checked(),
                }
                span {
                    class: "text-base-content",
                    "Enabled"
                }
            }
        }
    }
}

// Keeps them in the order they're shown in
fn toggle(mut settings: Signal<WebhookSettings>, toggled: EventType) {
    let mut settings = settings.write();
    let event_types = all::<EventType>()
        .filter(|event_type| settings.event_types.contains(event_type) != (*event_type == toggled))
        .collect();
    settings.event_types = event_types;
}
