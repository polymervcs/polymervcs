use common::{get_workspace, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace_db, workspace_db_path};
use iced::Task;

use crate::pvcsmessage::{PVCSGUIMessage, WorkspaceMessage};

pub fn task(msg: WorkspaceMessage) -> Task<PVCSGUIMessage> {
    match msg {
        WorkspaceMessage::Open{ workspace_dir } => {
            let Ok(workspace_db) = open_workspace_db(&workspace_db_path(&workspace_dir)) else { 
                return Task::none();
            };
            let workspace = get_workspace(&workspace_db).unwrap();

            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            let Some(user_id) = config.get_active_user_id() else {
                return Task::none();
            };
            
            config.workspaces.insert(workspace_dir.clone());
            config.singed_in_state = Some(SignInState::ActiveWorkspace(user_id, workspace.repository_url, workspace_dir));
            let _ = config.write(&LocalConfig::path());

            Task::none()
        },
        WorkspaceMessage::Close{ workspace_dir }  => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            
            let Ok(workspace_db) = open_workspace_db(&workspace_db_path(&workspace_dir)) else { 
                config.singed_in_state = None;
                let _ = config.write(&LocalConfig::path());
                return Task::none();
            };

            let workspace = get_workspace(&workspace_db).unwrap();

            let Some(user_id) = config.get_active_user_id() else {
                return Task::none();
            };

            config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(workspace.repository_url)));
            let _ = config.write(&LocalConfig::path());

            Task::none()
        },
    }
}