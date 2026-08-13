use common::auth::{permission::PermissionType, role::ROLE_ADMIN_NAME, rolewithpermissions::RoleWithPermissions};
use dioxus::prelude::*;
use enum_iterator::all;

#[component]
pub fn PermissionRow(
    permission_type: PermissionType,
    draft: Signal<Vec<RoleWithPermissions>>,
    can_edit: bool,
    working: bool,
    onedit: EventHandler,
) -> Element {
    let permission_name = get_permission_name(&permission_type);

    rsx! {
        tr {
            key: "{permission_name}",
            td { "{permission_name}" }
            for (index, role) in draft.read().iter().cloned().enumerate() {
                td {
                    key: "{permission_name}:{role.name}",
                    class: "text-center",
                    input {
                        class: "checkbox checkbox-sm",
                        r#type: "checkbox",
                        "aria-label": "{permission_name} as the {role.name} role",
                        checked: role.permissions.contains(&permission_type),
                        disabled: !can_edit || working || role.name == ROLE_ADMIN_NAME,
                        onchange: {
                            let permission_type = permission_type.clone();
                            move |_| {
                                toggle(draft, index, &permission_type);
                                onedit.call(());
                            }
                        },
                    }
                }
            }
        }
    }
}

fn toggle(mut draft: Signal<Vec<RoleWithPermissions>>, index: usize, permission_type: &PermissionType) {
    let mut draft = draft.write();
    let Some(role) = draft.get_mut(index) else { return; };

    let granted = !role.permissions.contains(permission_type);

    let permissions = all::<PermissionType>().into_iter()
        .filter(|candidate| match candidate == permission_type {
            true => granted,
            false => role.permissions.contains(candidate),
        })
        .collect();

    role.permissions = permissions;
}

pub fn get_permission_name(permission_type: &PermissionType) -> &'static str {
    match permission_type {
        PermissionType::UserCreate => "Invite users",
        PermissionType::UserDelete => "Remove users",
        PermissionType::UserList => "List users",
        PermissionType::PermissionList => "List permissions",
        PermissionType::PermissionEdit => "Edit permissions",
    }
}