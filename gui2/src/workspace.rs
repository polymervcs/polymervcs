use std::path::PathBuf;

use common::db::user::UserId;
use dioxus::prelude::*;
use url::Url;

use crate::components::{branches, commits, pendingchanges};

#[component]
pub fn workspace(user_id: UserId, url: Url, dir: PathBuf) -> Element {
    rsx! {
        div { class: "tabs tabs-border",
            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Pending Changes", checked: true },
            div { class: "tab-content p-1",
                pendingchanges::pending_changes { 
                    workspace_dir: dir,
                }
            }

            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Branches" },
            div { class: "tab-content", 
                branches::branches {  }
            }

            input { r#type: "radio", name: "workspace", class: "tab", aria_label: "Commits" },
            div { class: "tab-content", 
                commits::commits {  }
            }
        }
    }
}