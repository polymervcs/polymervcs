use iced::Task;

use crate::{pvcsmessage::{PVCSGUIMessage, ViewMessage}, View, PVCSGUI};

pub fn task(gui: &mut PVCSGUI, msg: ViewMessage) -> Task<PVCSGUIMessage> {
    match msg {
        ViewMessage::Home(msg) => {
            let View::Home(home) = &mut gui.active_view else {
                return Task::none();
            };
            
            home.update(msg)
        },
        ViewMessage::Signin(msg) =>  {
            let View::Signin(signin) = &mut gui.active_view else {
                return Task::none();
            };
            
            signin.update(msg)       
        },
        ViewMessage::Workspace(msg) => {
            let View::Workspace(workspace_view) = &mut gui.active_view else {
                return Task::none();
            };
    
            workspace_view.update(msg)
        },
    }    
}