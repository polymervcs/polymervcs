use tokio::sync::broadcast::Sender;

use crate::appmessage::AppMessage;

pub fn workspace_name_request(tx: Sender<AppMessage>) -> String {
    "Workspace".to_owned()
}