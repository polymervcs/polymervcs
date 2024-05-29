use tokio::sync::broadcast::Sender;

use crate::appmessage::AppMessage;

pub fn workspace_name_request(tx: Sender<AppMessage>) -> String {
    "Test Workspace 1,2,3".to_owned()
}