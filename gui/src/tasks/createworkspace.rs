use common::{client::createworkspace::create_workspace, localconfig::localconfig::{LocalConfig, SignInState}};
use iced::{futures::SinkExt, stream::try_channel, Task};

use crate::{pvcsmessage::{CreateWorkspaceMessage, PVCSGUIMessage, ViewMessage}, views::home::Message};

pub fn task(msg: CreateWorkspaceMessage) -> Task<PVCSGUIMessage> {
    match msg {
        CreateWorkspaceMessage::CreateWorkspace { repo_url, user_id, name, dir } => {
            let workspace_dir = dir.join(name.clone());
            Task::stream(try_channel(1, move |mut output| async move {
                let _ = output.send(CreateWorkspaceMessage::InProgress).await;

                let config = LocalConfig::read(&LocalConfig::path()).unwrap();
                let token = config.get_active_session_access_token()?;
                let _ = create_workspace(&token, &repo_url, &user_id, &name, &dir,).await;

                let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                config.workspaces.insert(workspace_dir.clone());
                config.singed_in_state = Some(SignInState::ActiveWorkspace(user_id, repo_url, workspace_dir));
                let _ = config.write(&LocalConfig::path());
                    
                let _ = output.send(CreateWorkspaceMessage::Result(Ok(()))).await;
                Ok(())
            })).map(|res| match res {
                Ok(res) => PVCSGUIMessage::CreateWorkspace(res),
                Err(err) => PVCSGUIMessage::CreateWorkspace(CreateWorkspaceMessage::Result(Err(err))),
            })
        },
        _ => Task::done(PVCSGUIMessage::View(ViewMessage::Home(Message::CreateWorkspace(msg)))),
    }
}