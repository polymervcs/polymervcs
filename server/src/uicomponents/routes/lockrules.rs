use common::{auth::permission::PermissionType, db::lockrule::LockRuleId};
use dioxus::prelude::*;

use commonui::components::icons::{pencil::Pencil, trash::Trash};

use crate::{api::protected::{lockrules::{delete_lock_rule_route, get_all_lock_rule_branches, get_all_lock_rules, patch_lock_rule, post_lock_rules}, permissions::get_permissions_for_user}, uicomponents::{hooks::uselocalstorageloginsession::use_local_storage_login_session, lockrulefields::{LockRuleDraft, LockRuleFields}}};

#[derive(Debug, PartialEq)]
enum ComponentState {
    None,
    Working,
    Saved,
    Failed(String),
}

#[derive(Clone, PartialEq)]
enum LockRuleModal {
    None,
    Edit(LockRuleId),
    Delete(LockRuleId),
}

#[component]
pub fn LockRules() -> Element {
    let mut component_state = use_signal(|| ComponentState::None);
    let login_session = use_local_storage_login_session();
    let Some(login_session) = login_session.get() else { return rsx! { }};

    let mut lock_rules_resource = use_resource(move || async move {
        dioxus::Ok(get_all_lock_rules().await?)
    });
    // None when the user cannot edit lock rules, otherwise the branches they can choose as destinations
    let editable_branches_resource = use_resource(move || async move {
        let user_permissions = get_permissions_for_user(login_session.user.id).await?;
        if !user_permissions.contains(&PermissionType::LockRuleEdit) {
            return dioxus::Ok(None);
        }
        dioxus::Ok(Some(get_all_lock_rule_branches().await?))
    });

    let lock_rules = lock_rules_resource.suspend()?;
    let editable_branches = editable_branches_resource.suspend()?;

    let rows = use_memo(move || match &*lock_rules.read() {
        Ok(lock_rules) => lock_rules.clone(),
        Err(_) => vec![],
    });
    let branches = use_memo(move || match &*editable_branches.read() {
        Ok(Some(branches)) => branches.clone(),
        _ => vec![],
    });

    let load_error = use_memo(move || {
        match (lock_rules.read().as_ref(), editable_branches.read().as_ref()) {
            (Err(err), _) |
            (_, Err(err)) => Some(err.clone()),
            (_, _) => None,
        }
    });

    let mut new_draft = use_signal(LockRuleDraft::default);
    let mut edit_draft = use_signal(LockRuleDraft::default);
    let mut lock_rule_modal = use_signal(|| LockRuleModal::None);

    let onaddlockrule = move |e: Event<FormData>| async move {
        e.prevent_default();
        let draft = new_draft.cloned();

        component_state.set(ComponentState::Working);

        match post_lock_rules(draft.patterns.clone(), draft.destination_ids(), draft.excluded_branches.clone()).await {
            Ok(lock_rule_ids) => {
                info!("Added {} lock rules", lock_rule_ids.len());
                new_draft.set(LockRuleDraft::default());
                component_state.set(ComponentState::Saved);
                lock_rules_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmedit = move |_| async move {
        let LockRuleModal::Edit(lock_rule_id) = lock_rule_modal.cloned() else { return; };
        let draft = edit_draft.cloned();

        lock_rule_modal.set(LockRuleModal::None);
        component_state.set(ComponentState::Working);

        match patch_lock_rule(lock_rule_id, draft.patterns.concat(), draft.destination_ids(), draft.excluded_branches.clone()).await {
            Ok(()) => {
                info!("Edited a lock rule");
                component_state.set(ComponentState::Saved);
                lock_rules_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let onconfirmdelete = move |_| async move {
        let LockRuleModal::Delete(lock_rule_id) = lock_rule_modal.cloned() else { return; };

        lock_rule_modal.set(LockRuleModal::None);
        component_state.set(ComponentState::Working);

        match delete_lock_rule_route(lock_rule_id).await {
            Ok(()) => {
                info!("Deleted a lock rule");
                component_state.set(ComponentState::Saved);
                lock_rules_resource.restart();
            },
            Err(err) => component_state.set(ComponentState::Failed(err.to_string())),
        }
    };

    let can_edit = matches!(&*editable_branches.read(), Ok(Some(_)));
    let working = *component_state.read() == ComponentState::Working;

    rsx! {
        div {
            class: "bg-base-100 w-full",
            div {
                class: "flex flex-col gap-8 max-w-3xl mx-auto p-8",
                h1 {
                    class: "text-2xl font-title font-bold",
                    "Lock Rules"
                }

                if let ComponentState::Failed(message) = &*component_state.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{message}" },
                    }
                }
                if let ComponentState::Saved = &*component_state.read() {
                    div {
                        class: "alert alert-success", role: "alert",
                        span { "The lock rules have been updated" },
                    }
                }
                if let Some(err) = &*load_error.read() {
                    div {
                        class: "alert alert-error", role: "alert",
                        span { "{err}" },
                    }
                }

                div {
                    class: "overflow-x-auto",
                    table {
                        class: "table",
                        thead {
                            tr {
                                th { "File pattern" }
                                th { "Destinations" }
                                th { "Excluded branches" }
                                th { }
                            }
                        }
                        tbody {
                            for lock_rule in &*rows.read() {
                                tr {
                                    key: "{lock_rule.lock_rule_id}",
                                    td {
                                        class: "align-top",
                                        code { class: "font-mono", "{lock_rule.pattern}" }
                                    }
                                    td {
                                        class: "align-top",
                                        div {
                                            class: "flex flex-wrap gap-1",
                                            for destination in &lock_rule.destinations {
                                                span {
                                                    key: "{destination.branch_id}",
                                                    class: "badge badge-sm badge-outline font-mono",
                                                    "{destination.full_branch_name}"
                                                }
                                            }
                                        }
                                    }
                                    td {
                                        class: "align-top",
                                        if lock_rule.excluded_branches.is_empty() {
                                            span { class: "opacity-50", "None" }
                                        } else {
                                            div {
                                                class: "flex flex-col gap-1",
                                                for excluded_branch in &lock_rule.excluded_branches {
                                                    code { class: "font-mono", "{excluded_branch}" }
                                                }
                                            }
                                        }
                                    }
                                    td {
                                        class: "text-right align-top whitespace-nowrap",
                                        if can_edit {
                                            button {
                                                class: "btn btn-ghost btn-sm",
                                                r#type: "button",
                                                title: "Edit lock rule",
                                                "aria-label": "Edit lock rule",
                                                disabled: working,
                                                onclick: {
                                                    let lock_rule = lock_rule.clone();
                                                    move |_| {
                                                        edit_draft.set(LockRuleDraft::from(&lock_rule));
                                                        lock_rule_modal.set(LockRuleModal::Edit(lock_rule.lock_rule_id.clone()));
                                                    }
                                                },
                                                Pencil { class: "h-[1.25em]" }
                                            }
                                            button {
                                                class: "btn btn-ghost btn-sm text-error",
                                                r#type: "button",
                                                title: "Delete lock rule",
                                                "aria-label": "Delete lock rule",
                                                disabled: working,
                                                onclick: {
                                                    let lock_rule_id = lock_rule.lock_rule_id.clone();
                                                    move |_| lock_rule_modal.set(LockRuleModal::Delete(lock_rule_id.clone()))
                                                },
                                                Trash { class: "h-[1.25em]" }
                                            }
                                        }
                                    }
                                }
                            }
                            if rows.read().is_empty() {
                                tr {
                                    td {
                                        class: "text-center opacity-70",
                                        colspan: "4",
                                        "There are no lock rules yet"
                                    }
                                }
                            }
                        }
                    }
                }

                if can_edit {
                    div {
                        class: "card bg-base-200",
                        div {
                            class: "card-body",
                            h2 {
                                class: "card-title text-lg",
                                "Add lock rules"
                            }
                            form {
                                class: "flex flex-col gap-4",
                                onsubmit: onaddlockrule,
                                LockRuleFields {
                                    draft: new_draft,
                                    branches: branches.cloned(),
                                    disabled: working,
                                    single_pattern: false,
                                }
                                button {
                                    class: "btn btn-submit self-start",
                                    r#type: "submit",
                                    disabled: !new_draft.read().is_valid() || working,
                                    match new_draft.read().patterns.len() {
                                        0 | 1 => "Add lock rule".to_string(),
                                        count => format!("Add {count} lock rules"),
                                    }
                                }
                            }
                        }
                    }
                } else {
                    p {
                        class: "text-sm opacity-70",
                        "You can see the lock rules, but only a role with \"Edit lock rules\" can change them."
                    }
                }
            }
        }

        if let LockRuleModal::Edit(_) = &*lock_rule_modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Edit lock rule"
                    }
                    div {
                        class: "flex flex-col gap-4 py-4",
                        LockRuleFields {
                            draft: edit_draft,
                            branches: branches.cloned(),
                            disabled: false,
                            single_pattern: true,
                        }
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| lock_rule_modal.set(LockRuleModal::None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-submit",
                            r#type: "button",
                            disabled: !edit_draft.read().is_valid(),
                            onclick: onconfirmedit,
                            "Save"
                        }
                    }
                }
            }
        } else if let LockRuleModal::Delete(_) = &*lock_rule_modal.read() {
            div {
                class: "modal modal-open", role: "dialog",
                div {
                    class: "modal-box",
                    h3 {
                        class: "text-lg font-bold",
                        "Delete lock rule"
                    }
                    p {
                        class: "py-4",
                        "This lock rule will be permanently removed. This cannot be undone."
                    }
                    div {
                        class: "modal-action",
                        button {
                            class: "btn btn-ghost",
                            r#type: "button",
                            onclick: move |_| lock_rule_modal.set(LockRuleModal::None),
                            "Cancel"
                        }
                        button {
                            class: "btn btn-error",
                            r#type: "button",
                            onclick: onconfirmdelete,
                            "Delete"
                        }
                    }
                }
            }
        }
    }
}
