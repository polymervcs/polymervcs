use std::sync::Arc;

use common::{client::signout, localconfig::localconfig::LocalConfig, workspace_db_path};
use iced::{futures::SinkExt, stream::channel, Task};

use crate::{pvcsmessage::{PVCSGUIMessage, SignInMessage, SignOutMessage, ViewMessage}, views::signin::Message};

pub fn task(msg: SignOutMessage) -> Task<PVCSGUIMessage> {    
    match msg {
        SignOutMessage::SignOut{ workspace_dir } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::Signin(SignInMessage::InProgress)).await;
                let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match signout::signout(&mut local_config, &workspace_db_path(&workspace_dir)).await {
                    Ok(_) => PVCSGUIMessage::Signout(SignOutMessage::Result(Ok(()))),
                    Err(err) => PVCSGUIMessage::Signout(SignOutMessage::Result(Err(Arc::new(err)))),
                };
                let _ = output.send(result).await;
            }))

        },
        _ => Task::done(PVCSGUIMessage::View(ViewMessage::Signin(Message::SignOutMessage(msg))))
    }

    
}