use common::localconfig::localconfig::{LocalConfig, SignInState};
use iced::Task;

use crate::pvcsmessage::{PVCSGUIMessage, WorkspaceMessage};

pub fn task(msg: WorkspaceMessage) -> Task<PVCSGUIMessage> {
    match msg {
        WorkspaceMessage::Open{ workspace_dir } => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            let Some(user_id) = config.get_active_user_id() else {
                return Task::none();
            };
            
            let Some(repo_url) = config.get_active_server() else {
                return Task::none();
            };

            config.workspaces.insert(workspace_dir.clone());
            config.sign_in_state = Some(SignInState::ActiveWorkspace(user_id, repo_url, workspace_dir));
            let _ = config.write(&LocalConfig::path());

            Task::none()
        },
        WorkspaceMessage::Close => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            let Some(user_id) = config.get_active_user_id() else {
                return Task::none();
            };

            config.sign_in_state = Some(SignInState::SignedIn(user_id, config.get_active_server()));
            let _ = config.write(&LocalConfig::path());

            Task::none()
        },
    }
}