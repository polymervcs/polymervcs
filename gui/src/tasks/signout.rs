use std::sync::Arc;

use common::{client::signout, localconfig::localconfig::LocalConfig};
use iced::{futures::SinkExt, stream::channel, Task};

use crate::{pvcsmessage::{PVCSGUIMessage, SignOutMessage, ViewMessage}, views::signin::Message, PVCSGUI};

pub fn task(msg: SignOutMessage) -> Task<PVCSGUIMessage> {    
    match msg {
        SignOutMessage::SignOut => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::Signout(SignOutMessage::InProgress)).await;
                let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match signout::signout(&mut local_config).await {
                    Ok(_) => PVCSGUIMessage::Signout(SignOutMessage::Result(Ok(()))),
                    Err(err) => PVCSGUIMessage::Signout(SignOutMessage::Result(Err(Arc::new(err)))),
                };
                let _ = output.send(result).await;
            }))

        },
        _ => Task::done(PVCSGUIMessage::View(ViewMessage::Signin(Message::SignOutMessage(msg))))
    }

    
}