use std::sync::Arc;

use common::{client::signin, db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}};
use iced::{futures::SinkExt, stream::channel, Task};

use crate::{pvcsmessage::{PVCSGUIMessage, SignInMessage, ViewMessage}, views::signin::Message};

pub fn task(msg: SignInMessage) -> Task<PVCSGUIMessage> {    
    match msg {
        SignInMessage::SignIn { email, password } => {
            Task::stream(channel(1, move |mut output| async move {
                let _ = output.send(PVCSGUIMessage::Signin(SignInMessage::InProgress)).await;
                let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let result = match signin::signin(&email, &password).await {
                    Ok(session) => {
                        let user_id = UserId::from(&session.user.id);
                        local_config.sessions.insert(user_id, session); 
                        local_config.singed_in_state = Some(SignInState::SignedIn(user_id, None));
                        let _ = local_config.write(&LocalConfig::path());
                        PVCSGUIMessage::Signin(SignInMessage::Result(Ok(())))
                    },
                    Err(err) => {
                        PVCSGUIMessage::Signin(SignInMessage::Result(Err(Arc::new(err))))
                    },
                };
                let _ = output.send(result).await;
            }))

        },
        _ => Task::done(PVCSGUIMessage::View(ViewMessage::Signin(Message::SignInMessage(msg))))
    }

    
}