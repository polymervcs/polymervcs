use std::collections::{HashMap, HashSet};

use common::auth::{permission::PermissionType, role::RoleId};
use dioxus::prelude::*;

#[component]
pub fn RolePermissionRow(
    permission_type: PermissionType,
    draft: Signal<HashMap<RoleId, HashSet<PermissionType>>>,
    can_role_edit: bool, 
    working: bool,
    onedit: EventHandler,
) -> Element {
    let permission_name = get_permission_name(&permission_type);

    rsx! {
        tr {
            key: "{permission_name}",
            td { "{permission_name}" }
            for (role_id, permissions) in &*draft.read() {
                td {
                    key: "{role_id}",
                    class: "text-center",
                    input {
                        class: "checkbox checkbox-sm",
                        r#type: "checkbox",
                        "aria-label": "{permission_name}",
                        checked: permissions.contains(&permission_type) || role_id == &RoleId::ADMIN,
                        disabled: !can_role_edit || working || role_id == &RoleId::ADMIN,
                        onchange: {
                            let permission_type = permission_type.clone();
                            let role_id = *role_id;
                            move |_| {
                                toggle(draft, &role_id, &permission_type);
                                onedit.call(());
                            }
                        },
                    }
                }
            }
        }
    }
}

fn toggle(mut draft: Signal<HashMap<RoleId, HashSet<PermissionType>>>, role_id: &RoleId, permission_type: &PermissionType) {
    let mut draft = draft.write();
    let Some(role_permissions) = draft.get_mut(&role_id) else { return; };

    if role_permissions.contains(&permission_type) {
        let _ = role_permissions.remove(&permission_type);
    } else {
        let _ = role_permissions.insert(permission_type.clone());
    }
}

pub fn get_permission_name(permission_type: &PermissionType) -> &'static str {
    match permission_type {
        PermissionType::UserCreate => "Invite users",
        PermissionType::UserDelete => "Remove users",
        PermissionType::UserResetPassword => "Reset user passwords",
        PermissionType::UserEditRole => "Change user roles",
        PermissionType::UserList => "List users",
        PermissionType::PermissionList => "List permissions",
        PermissionType::RoleList => "List roles",
        PermissionType::RoleEdit => "Edit roles",
        PermissionType::BranchList => "List branches",
        PermissionType::BranchCreate => "Create branches",
        PermissionType::BranchEdit => "Edit branches",
        PermissionType::BranchEditOwn => "Edit own branches",
        PermissionType::BranchDelete => "Delete branches",
        PermissionType::BranchDeleteOwn => "Delete own branches",
        PermissionType::CommitList => "List commits",
        PermissionType::CommitCreate => "Create commits",
        PermissionType::CommitEdit => "Edit commits",
        PermissionType::CommitEditOwn => "Edit own commits",
        PermissionType::CommitDelete => "Delete commits",
        PermissionType::CommitDeleteOwn => "Delete own commits",
        PermissionType::BlobDownload => "Download files",
        PermissionType::MergeStart => "Start merges",
        PermissionType::Merge => "Merge",
        PermissionType::LockList => "List file locks",
        PermissionType::LockCreate => "Lock files",
        PermissionType::LockRelease => "Release and remove any file lock",
        PermissionType::LockReleaseOwn => "Release and remove own file locks",
        PermissionType::LockRuleList => "List lock rules",
        PermissionType::LockRuleEdit => "Edit lock rules",
        PermissionType::WebhookList => "List webhooks",
        PermissionType::WebhookEdit => "Edit webhooks",
        PermissionType::ServiceUserEdit => "Edit service users and their tokens",
        PermissionType::DbSync => "Sync the database",
        PermissionType::EventStream => "Listen to events",
    }
}