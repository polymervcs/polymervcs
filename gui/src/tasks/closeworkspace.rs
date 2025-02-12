use common::localconfig::localconfig::{LocalConfig, SignInState};
use iced::Task;

use crate::pvcsmessage::PVCSGUIMessage;

pub fn task() -> Task<PVCSGUIMessage> {
    let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
    let Some(user_id) = config.get_active_user_id() else {
        return Task::none();
    };
    config.singed_in_state = Some(SignInState::SignedIn(user_id, config.get_active_server()));
    let _ = config.write(&LocalConfig::path());
    Task::none()
}