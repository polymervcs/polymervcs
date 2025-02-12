use common::localconfig::localconfig::{LocalConfig, SignInState};
use iced::Task;

use crate::pvcsmessage::{PVCSGUIMessage, ServerMessage};

pub fn task(msg: ServerMessage) -> Task<PVCSGUIMessage> {
    match msg {
        ServerMessage::Add { repo_url, user_id } => {
            let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
            
            let mut servers = config.servers.remove(&user_id).unwrap_or_default();
            servers.insert(repo_url.clone());
            config.servers.insert(user_id, servers.clone());
            config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
            let _ = config.write(&LocalConfig::path());
            Task::none()
        },
        ServerMessage::Remove { repo_url, user_id } => {
            let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
            if let Some(servers) = local_config.servers.get_mut(&user_id) {
                servers.remove(&repo_url);                            
            }
            local_config.singed_in_state = Some(SignInState::SignedIn(user_id, None));
            let _ = local_config.write(&LocalConfig::path());
            Task::none()
        },
        ServerMessage::Select { repo_url, user_id } => {
            let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
            local_config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
            let _ = local_config.write(&LocalConfig::path());
            Task::none()
        },
    }
}