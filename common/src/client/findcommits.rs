use std::{collections::HashMap, path::PathBuf};

use crate::{client::{BranchParentDisplayData, CommitDisplayData, FindCommitsAndDisplayData}, db::{branch::Branch, commit::{Commit, CommitId}, user::User}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, pvcserror::PVCSError, workspace::op::shouldupdatedb::open_and_update_db};

pub async fn find_commits<'a>(local_config: &LocalConfig, workspace_dir: &PathBuf) -> Result<Vec<Commit>, PVCSError> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let bearer_token = local_config.get_session_access_token(&workspace.user_id)?;
    let mut db = open_and_update_db(&workspace.repository_url, &bearer_token, workspace_dir).await?;

    Ok(Commit::all().exec(&mut db).await?)
}

pub async fn find_commits_and_display_data(workspace_dir: &PathBuf) -> Result<FindCommitsAndDisplayData, PVCSError> {
    let mut db = open_db(&workspace_dir).await?;

    let branches: Vec<Branch> = Branch::all().exec(&mut db).await?;

    let mut branch_parents = HashMap::new();
    for branch in &branches {
        let Some(parent_branch) = Branch::get_parent(&mut db, &branch).await? else { continue; };
        branch_parents.insert(branch.branch_id.clone(), BranchParentDisplayData{
            branch: branch.clone(),
            parent_branch,
        });
    }

    let commits: Vec<Commit> = Commit::all().exec(&mut db).await?;

    let mut commit_branch_lookup = HashMap::new();
    let mut branch_lookup = HashMap::new();
    let mut commit_user_lookup = HashMap::new();
    let mut user_lookup  = HashMap::new();

    for commit in &commits {
        let Some(branch) = CommitId::get_branch(&mut db, &commit.commit_id).await? else { continue; };
        commit_branch_lookup.insert(commit.commit_id.0, branch.branch_id.0);
        if branch_lookup.contains_key(&branch.branch_id.0) { continue; };
        branch_lookup.insert(branch.branch_id.0, branch);
    }

    for commit in &commits {
        let Some(user) = User::filter_by_user_id(commit.user_id).first().exec(&mut db).await? else { continue; };
        commit_user_lookup.insert(&commit.commit_id.0, user.user_id.0);
        if user_lookup.contains_key(&user.user_id.0) { continue; };
        user_lookup.insert(user.user_id.0, user);
    }

    let commit_display_data = commits.iter().map(|c| {
        let branch_name = commit_branch_lookup.get(&c.commit_id.0)
            .and_then(|b| branch_lookup.get(b))
            .and_then(|b| Some(b.name.clone()))
            .unwrap_or_default();

        let branch_id = commit_branch_lookup.get(&c.commit_id.0)
            .and_then(|b| branch_lookup.get(b))
            .and_then(|b| Some(b.branch_id.clone()))
            .unwrap_or_default();

        let user_name = commit_user_lookup.get(&c.commit_id.0)
            .and_then(|u| user_lookup.get(u))
            .and_then(|u| Some(u.email.clone()))
            .unwrap_or_default();

        CommitDisplayData {
            branch_name,
            branch_id,
            user_email: user_name,
            commit_id: c.commit_id.clone(),
            message: c.message.clone(),
            creation_time: c.creation_time.clone(),
        }
    }).collect();

    let branch_lookup = branches.into_iter()
        .map(|b| (b.branch_id.clone(), b))
        .collect::<HashMap<_, _>>();

    Ok(FindCommitsAndDisplayData {
        commits: commit_display_data,
        branches: branch_lookup,
        branch_parents
    })
}
