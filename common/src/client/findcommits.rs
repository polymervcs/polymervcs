use std::{collections::HashMap, path::PathBuf};

use chrono::{Days, Utc};
use uuid::Uuid;

use crate::{db::{commit::{Commit, CommitId}, datetime::DateTime, file::FileId, user::{User, UserId}}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

pub async fn find_commits<'a>(local_config: &LocalConfig, workspace_dir: &PathBuf) -> Result<Vec<Commit>, PVCSError> {
    let workspace_db = open_workspace_db(workspace_dir)?;
    let workspace = get_workspace(&workspace_db)?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;
 
    let r = db.r_transaction()?;
    Ok(r.scan().primary::<Commit>()?.all()?
        .filter_map(|b| b.ok())
        .collect()
    )
}

#[derive(Debug, Clone)]
pub struct CommitDisplayData {
    pub commit: Commit,
    pub branch_name: String,
    pub user_email: String,
}

pub async fn find_commits_and_display_data(workspace_dir: &PathBuf)
    -> Result<(Vec<CommitDisplayData>, HashMap<String, String>), PVCSError> {
    let branch_name = "/main/";
    let child_branch_name = "/main/child-branch/";
    let user_email = "email@example.com";

    let mut cdd = vec![];
    for i in 0u64..=1u64 {
        cdd.push(
            CommitDisplayData {
            commit: Commit {
                commit_id: CommitId(i),
                root_file_id: FileId(Uuid::new_v4()),
                message: format!("Commit {i}").to_string(),
                creation_time: DateTime(Utc::now().checked_add_days(Days::new(i)).unwrap()),
                user_id: UserId::default(),
            },
            branch_name: branch_name.to_string(),
            user_email: user_email.to_string(),
        },
        )
    }

    for i in 2u64..=3u64 {
        cdd.push(
            CommitDisplayData {
            commit: Commit {
                commit_id: CommitId(i),
                root_file_id: FileId(Uuid::new_v4()),
                message: format!("Commit {i}").to_string(),
                creation_time: DateTime(Utc::now().checked_add_days(Days::new(i)).unwrap()),
                user_id: UserId::default(),
            },
            branch_name: child_branch_name.to_string(),
            user_email: user_email.to_string(),
        },
        )
    }

    for i in 4u64..=5u64 {
        cdd.push(
            CommitDisplayData {
            commit: Commit {
                commit_id: CommitId(i),
                root_file_id: FileId(Uuid::new_v4()),
                message: format!("Commit {i}").to_string(),
                creation_time: DateTime(Utc::now().checked_add_days(Days::new(i)).unwrap()),
                user_id: UserId::default(),
            },
            branch_name: branch_name.to_string(),
            user_email: user_email.to_string(),
        },
        )
    }

    let mut branch_parent_lookup = HashMap::new();
    branch_parent_lookup.insert(child_branch_name.to_string(),branch_name.to_string());

    return Ok((cdd, branch_parent_lookup));
    
    // let db = open_db(&workspace_dir)?;
    // let r = db.r_transaction()?;

    // let commits: Vec<Commit> = r.scan().primary::<Commit>()?.all()?
    //     .filter_map(|b| b.ok())
    //     .collect();

    // let mut commit_branch_lookup = HashMap::new();
    // let mut branch_lookup = HashMap::new();
    // let mut commit_user_lookup = HashMap::new();
    // let mut user_lookup  = HashMap::new();

    // for commit in &commits {
    //     let Some(branch) = CommitId::get_branch(&r, &commit.commit_id)? else { continue; };
    //     commit_branch_lookup.insert(commit.commit_id.0, branch.branch_id.0);
    //     if branch_lookup.contains_key(&branch.branch_id.0) { continue; };
    //     branch_lookup.insert(branch.branch_id.0, branch);
    // }

    // for commit in &commits {
    //     let Some(user) = r.get().primary::<User>(commit.user_id)? else { continue; };
    //     commit_user_lookup.insert(&commit.commit_id.0, user.user_id.0);
    //     if user_lookup.contains_key(&user.user_id.0) { continue; };
    //     user_lookup.insert(user.user_id.0, user);
    // }

    // Ok(commits.iter().map(|c| {
    //     let branch_name = commit_branch_lookup.get(&c.commit_id.0)
    //         .and_then(|b| branch_lookup.get(b))
    //         .and_then(|b| Some(b.name.clone()))
    //         .unwrap_or_default();

    //     let user_name = commit_user_lookup.get(&c.commit_id.0)
    //         .and_then(|u| user_lookup.get(u))
    //         .and_then(|u| Some(u.email.clone()))
    //         .unwrap_or_default();

    //     CommitDisplayData { commit: c.clone(), branch_name, user_email: user_name }
    // }).collect())
}