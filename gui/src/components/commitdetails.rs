use std::collections::HashMap;

use common::db::{commit::Commit, user::UserId};
use dioxus::{fullstack::Loader, prelude::*};
use jiff::tz::TimeZone;

use crate::views::workspace::{Message, SendWorkspaceMsg};

#[component]
pub fn CommitDetails(
    send_workspace_msg: SendWorkspaceMsg,
    commit: ReadSignal<Commit>,
    branch_name: String,
    user_emails_by_id: Loader<HashMap<UserId, String>>,
) -> Element {
    let user_id = (&*commit.read()).user_id;
    let user = match user_emails_by_id.read().get(&user_id) {
        Some(email) => email.clone(),
        None => user_id.to_string(),
    };
    let creation_time = (&*commit.read()).creation_time.to_zoned(TimeZone::system()).strftime("%Y-%m-%d %-I:%M:%S%P").to_string();

    rsx! {
        div { class: "flex flex-col gap-4 text-sm",
            div {
                div { class: "flex items-baseline gap-2",
                    h3 { class: "shrink-0 text-base font-bold",
                        "Commit "
                        span { class: "text-primary", "{(&*commit.read()).commit_id}" }
                    }
                    span { class: "truncate opacity-70", title: "{branch_name}", "{branch_name}" }
                }
                p { class: "opacity-70 break-words", "by {user} on {creation_time}" }
            }
            div {
                div { class: "flex items-center justify-between mb-1",
                    h3 { class: "font-bold", "Message" }
                    button {
                        class: "btn btn-sm",
                        onclick: move |_| send_workspace_msg.call(Message::EditCommitMessage { commit }),
                        "Edit"
                    }
                }
                // Keeps the message's own line breaks, and wraps anything too long for the panel
                p { class: "whitespace-pre-wrap break-words", "{(&*commit.read()).message}" }
            }
        }
    }
}
