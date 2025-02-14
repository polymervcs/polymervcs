use crate::{localconfig::localconfig::LocalConfig, pvcserror::PVCSError};

pub async fn signout<'a>(local_config: &mut LocalConfig) -> Result<(), PVCSError> {   
    if let Some(user_id) = local_config.get_active_user_id() {
        local_config.sessions.remove(&user_id);
        local_config.servers.remove(&user_id);
    };
    
    local_config.sign_in_state = None;
    local_config.write(&LocalConfig::path())?;

    Ok(())
}
