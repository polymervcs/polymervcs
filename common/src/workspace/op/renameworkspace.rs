use std::path::Path;

use crate::{get_workspace, open_workspace_db, workspace::workspace::Workspace};

/// Changes what the workspace is called, leaving its folder where it is. Its locks stay its own, as they have its ID
/// rather than its name, so the server isn't told.
pub async fn rename_workspace(workspace_dir: &Path, name: &str) -> Result<(), anyhow::Error> {
    let name = name.trim();
    if name.is_empty() {
        return Err(anyhow::anyhow!("Enter a workspace name"));
    }

    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    Workspace::update_by_workspace_id(workspace.workspace_id)
        .name(name)
        .exec(&mut workspace_db)
        .await?;

    Ok(())
}
