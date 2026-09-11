use std::{collections::HashMap, path::PathBuf};

use crate::{client::{BranchParentDisplayData, CommitDisplayData, FindCommitsAndDisplayData, refresh::ensure_fresh_session}, db::{branch::Branch, commit::{Commit, CommitId}}, get_workspace, localconfig::localconfig::LocalConfig, open_db, open_workspace_db, workspace::op::shouldupdatedb::open_and_update_db};

pub async fn find_commits<'a>(workspace_dir: &PathBuf) -> Result<Vec<Commit>, anyhow::Error> {
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    let login_session = ensure_fresh_session(&mut local_config, &workspace.server_url).await?;
    let mut db = open_and_update_db(&workspace.server_url, &login_session.access_token, workspace_dir).await?;

    Ok(Commit::all().exec(&mut db).await?)
}

pub async fn find_commits_and_display_data(workspace_dir: &PathBuf) -> Result<FindCommitsAndDisplayData, anyhow::Error> {
    let mut db = open_db(&workspace_dir).await?;

    let branches: Vec<Branch> = Branch::all().exec(&mut db).await?;

    let mut branch_full_names = HashMap::new();
    let mut branch_parents = HashMap::new();
    for branch in &branches {
        let full_name = branch.branch_id.get_full_branch_name(&mut db).await
            .unwrap_or_else(|_| branch.name.clone());
        branch_full_names.insert(branch.branch_id.clone(), full_name);

        let Some(branch_parent) = branch.branch_parent().exec(&mut db).await? else { continue; };
        let parent = branch_parent.parent.0.clone();
        let Some(parent_branch) = Branch::get_from_parent(&mut db, &parent).await? else { continue; };
        branch_parents.insert(branch.branch_id.clone(), BranchParentDisplayData{
            branch: branch.clone(),
            parent_branch,
            parent,
        });
    }

    let commits: Vec<Commit> = Commit::all().exec(&mut db).await?;

    let mut commit_branch_lookup = HashMap::new();
    let mut branch_lookup = HashMap::new();

    for commit in &commits {
        let Some(branch) = CommitId::get_branch(&mut db, &commit.commit_id).await? else { continue; };
        commit_branch_lookup.insert(commit.commit_id.0, branch.branch_id.0);
        if branch_lookup.contains_key(&branch.branch_id.0) { continue; };
        branch_lookup.insert(branch.branch_id.0, branch);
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

        CommitDisplayData {
            branch_name,
            branch_id,
            commit_id: c.commit_id.clone(),
            message: c.message.clone(),
            creation_time: c.creation_time.clone(),
            user_id: c.user_id.clone(),
        }
    }).collect();

    let branch_lookup = branches.into_iter()
        .map(|b| (b.branch_id.clone(), b))
        .collect::<HashMap<_, _>>();

    Ok(FindCommitsAndDisplayData {
        commits: commit_display_data,
        branches: branch_lookup,
        branch_parents,
        branch_full_names,
    })
}
