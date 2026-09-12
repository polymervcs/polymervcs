use std::path::PathBuf;

use common::{db::{branch::Branch, commit::Commit}, get_working_parent_branch_and_commit, get_workspace, open_db, open_workspace_db, workspace::workspace::Workspace};
use dioxus::prelude::*;

pub(crate) type WorkspaceResource = Resource<Result<(Workspace, (Branch, String), Option<Commit>), anyhow::Error>>;

pub(crate) fn use_workspace_resource(workspace_dir: &PathBuf) -> WorkspaceResource {
    let workspace_dir = workspace_dir.clone();
    use_resource(move || {
        let workspace_dir = workspace_dir.clone();
        async move {
            let mut db = open_db(&workspace_dir).await?;

            let mut workspace_db = open_workspace_db(&workspace_dir).await?;
            let workspace = get_workspace(&mut workspace_db).await?;

            let ((parent_branch, parent_branch_full_name), parent_commit) = get_working_parent_branch_and_commit(&mut db, &workspace.working_parent).await?;
            Ok((workspace, (parent_branch, parent_branch_full_name), parent_commit))
        }
    })
} 