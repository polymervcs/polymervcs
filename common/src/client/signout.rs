use std::path::PathBuf;

use crate::{auth::validation::serverurl::ServerUrl, get_workspace, localconfig::localconfig::{GuiState, LocalConfig}, open_workspace_db};

pub async fn signout_from_workspace(workspace_dir: &PathBuf) -> Result<(), anyhow::Error> {   
    let mut workspace_db = open_workspace_db(workspace_dir).await?;
    let workspace = get_workspace(&mut workspace_db).await?;
    
    signout(&workspace.server_url)
}

pub fn signout(server_url: &ServerUrl) -> Result<(), anyhow::Error> {
    let mut local_config = LocalConfig::read(&LocalConfig::path())?;
    local_config.sessions.remove(server_url);    
    local_config.gui_state = GuiState::default();
    local_config.write(&LocalConfig::path())?;

    Ok(())
}
