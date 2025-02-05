mod pvcsmessage;

mod views;
mod widgets;
mod watcher;

use std::{path::PathBuf, sync::Arc};

use common::{client::{createworkspace::create_workspace, findbranches::find_branches, signin}, db::user::UserId, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace, pvcserror::PVCSError, workspace::op::refreshpending::refresh_pending, BLOBS_DIR, DATABASE_DIR, DB_PATH, PVCS_ROOT_DIR, WORKSPACE_DB_PATH};

use iced::{font, futures::{channel::mpsc::Sender, SinkExt}, stream::try_channel, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use pvcsmessage::{CreateWorkspaceMessage, DbQuery, DbResult, PVCSGUIMessage, WorkspaceRefreshMessage};
use views::{home::Home, signin::Signin, workspace::Workspace};
use watcher::{ConfigEvent, WorkspaceEvent};

fn main() -> Result<(), PVCSError> {
    LocalConfig::ensure_exists(&LocalConfig::path())?;

    iced::application(PVCSGUI::title, PVCSGUI::update, PVCSGUI::view)
        .subscription(PVCSGUI::subscription)
        .run_with(PVCSGUI::new)?;

    Ok(())
}

#[derive(Debug, Clone)]
pub enum View {
    Home(Home),
    Signin(Signin),
    Workspace(Workspace),
}

#[derive(Debug)]
struct PVCSGUI {
    active_view: View,
    workspace_watcher: Option<Sender<Option<PathBuf>>>,
}

impl PVCSGUI {
    fn new() -> (Self, Task<PVCSGUIMessage>) {
        let mut new = Self{
            active_view: View::Signin(Signin::new()),
            workspace_watcher: None, 
        };

        let tasks = Task::batch(vec![
            font::load(BOOTSTRAP_FONT_BYTES).map(PVCSGUIMessage::IconFontLoaded),
            new.init()
        ]);

        (new, tasks)
    } 

    fn init(&mut self) -> Task<PVCSGUIMessage> {        
        let config = LocalConfig::read(&LocalConfig::path()).unwrap();

        use common::localconfig::localconfig::SignInState;
        
        let (active_view, tasks) = match config.singed_in_state {
            Some(ref signed_in) => match signed_in {
                SignInState::SignedIn(user_id, selected) => {
                    (
                        View::Home(Home::new( user_id.clone(), None, config.servers.clone(), selected.clone())),
                        Task::none(),
                    )
                },
                SignInState::ActiveWorkspace(_, _, dir) => {
                    let (workspace, workspace_tasks) = Workspace::new(&dir);
                    (
                        View::Workspace(workspace),
                        workspace_tasks
                    )
                },
            },
            None => (View::Signin(Signin::new()), Task::none()) 
        };
        self.active_view = active_view;

        if let Some(ref mut workspace_watcher) = self.workspace_watcher {
            let dir = if let Some(SignInState::ActiveWorkspace(_, _, ref dir)) = config.singed_in_state {
                Some(dir.clone())
            } else {
                None
            };

            let _ = workspace_watcher.try_send(dir);
        }

        tasks
    }

    fn title(&self) -> String { "VCGUI".to_owned() }

    fn update(&mut self, msg: PVCSGUIMessage) -> Task<PVCSGUIMessage> {
        match msg {
            PVCSGUIMessage::None => Task::none(),
            PVCSGUIMessage::ConfigEvent(msg) => match msg {
                ConfigEvent::NotifyError(err) => {
                    eprintln!("{}", err.to_string());
                    Task::none()
                },
                ConfigEvent::Updated => {
                    self.init()
                },
            },
            PVCSGUIMessage::WorkspaceEvent(msg) => match msg {
                WorkspaceEvent::Init(sender) => {
                    self.workspace_watcher = Some(sender);
                    Task::none()
                },
                WorkspaceEvent::NotifyError(err) => {
                    eprintln!("{}", err.to_string());
                    Task::none()
                },
                WorkspaceEvent::File(_path_buf) => {
                    // TODO - Update workspace DB
                    Task::none()
                },
            },
            PVCSGUIMessage::DbQuery(msg) => match msg {
                DbQuery::GetBraches(db_path) => {
                    Task::stream(try_channel(1, move |mut output| async move {
                        let _ = output.send(DbResult::InProgress).await;                        
                        let _ = output.send(DbResult::GetBraches(
                            find_branches(&db_path).await
                            .map_err(|err| Arc::new(err)))
                        ).await;
                        Ok(())
                    })).map(|res| match res {
                        Ok(res) => PVCSGUIMessage::DbResult(res),
                        Err(err) => PVCSGUIMessage::DbResult(DbResult::GetBraches(Err(err))),
                    })
                },
            },
            PVCSGUIMessage::DbResult(msg) => match msg {
                DbResult::InProgress => Task::none(),
                DbResult::GetBraches(result) => match result {
                    Ok(branches) => Task::done(PVCSGUIMessage::Workspace(views::workspace::Message::SetBranches(branches))),
                    Err(err) => {
                        eprintln!("{}", err.to_string());
                        Task::none()
                    },
                },
            },
            PVCSGUIMessage::IconFontLoaded(_) => Task::none(),
            PVCSGUIMessage::Workspace(msg) => {
                let View::Workspace(workspace_view) = &mut self.active_view else {
                    return Task::none();
                };

                let Some(event) = workspace_view.update(msg) else {
                    return Task::none();
                };

                match event {
                    views::workspace::Event::Refresh => {
                        let workspace_view_dir = workspace_view.dir.clone();
                        Task::stream(try_channel(1, move |mut output| async move {
                            let _ = output.send(WorkspaceRefreshMessage::InProgress).await;

                            let config = LocalConfig::read(&LocalConfig::path()).unwrap();
                            let session_token = config.get_active_session_access_token()?;

                            let db_path = workspace_view_dir.join(PVCS_ROOT_DIR).join(DATABASE_DIR).join(DB_PATH);
                            let workspace_db_path = workspace_view_dir.join(PVCS_ROOT_DIR).join(DATABASE_DIR).join(WORKSPACE_DB_PATH);
                            let blobs_dir = workspace_view_dir.join(PVCS_ROOT_DIR).join(BLOBS_DIR);
                       
                            let _ = output.send(WorkspaceRefreshMessage::Result(
                                refresh_pending(&session_token, &db_path, &workspace_db_path, &blobs_dir).await
                                .map_err(|err| Arc::new(err)))
                            ).await;
                            Ok(())
                        })).map(|res| match res {
                            Ok(res) => PVCSGUIMessage::WorkspaceRefresh(res),
                            Err(err) => PVCSGUIMessage::WorkspaceRefresh(WorkspaceRefreshMessage::Result(Err(err))),
                        })
                    }, 
                    views::workspace::Event::Close => {
                        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        let Some(user_id) = config.get_active_user_id() else {
                            return Task::none();
                        };
                        config.singed_in_state = Some(SignInState::SignedIn(user_id, config.get_active_server()));
                        let _ = config.write(&LocalConfig::path());

                        Task::none()
                    },
                } 
            },
            PVCSGUIMessage::Home(msg) => {
                let View::Home(home) = &mut self.active_view else {
                    return Task::none();
                };
                
                let Some(event) = home.update(msg) else {
                    return Task::none();
                };

                use views::home::Event;
                match event {
                    Event::SignOut => {
                        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        if let Some(signed_in_state) = config.singed_in_state {
                            let user_id = match signed_in_state {
                                SignInState::SignedIn(user_id, _) => user_id,
                                SignInState::ActiveWorkspace(user_id, _, _) => user_id,
                            };      
                            
                            config.servers.remove(&user_id);
                            config.sessions.remove(&user_id);
                        }

                        
                        config.singed_in_state = None;
                        let _ = config.write(&LocalConfig::path());

                        Task::none()
                    },
                    Event::OpenWorkspace { dir } => {
                        let Ok((_, workspace)) = open_workspace(&dir) else { 
                            return Task::none();
                        };

                        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        let Some(user_id) = config.get_active_user_id() else {
                            return Task::none();
                        };
                        
                        config.workspaces.insert(dir.clone());
                        config.singed_in_state = Some(SignInState::ActiveWorkspace(user_id, workspace.repository_url, dir));
                        let _ = config.write(&LocalConfig::path());

                        Task::none()
                    },
                    Event::CreateWorkspace { repo_url, user_id, name, dir } => {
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
                    Event::AddServer{ repo_url, user_id } => {
                        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        
                        let mut servers = config.servers.remove(&user_id).unwrap_or_default();
                        servers.insert(repo_url.clone());
                        config.servers.insert(user_id, servers.clone());
                        config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
                        let _ = config.write(&LocalConfig::path());
                        Task::none()
                    },
                    Event::RemoveServer { repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        if let Some(servers) = local_config.servers.get_mut(&user_id) {
                            servers.remove(&repo_url);                            
                        }
                        local_config.singed_in_state = Some(SignInState::SignedIn(user_id, None));
                        let _ = local_config.write(&LocalConfig::path());
                        Task::none()
                    },
                    Event::ServerSelected { repo_url, user_id } => {
                        let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        local_config.singed_in_state = Some(SignInState::SignedIn(user_id, Some(repo_url)));
                        let _ = local_config.write(&LocalConfig::path());
                        Task::none()
                    }
                }
            },
            PVCSGUIMessage::Signin(msg) => {
                let View::Signin(signin) = &mut self.active_view else {
                    return Task::none();
                };
                
                let Some(event) = signin.update(msg) else {
                    return Task::none();
                };
                
                use views::signin::Event;
                match event {
                    Event::Signin { email, password } => {
                        Task::perform(async move {
                            let mut local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                            match signin::signin(&email, &password).await {
                                Ok(session) => {
                                    let user_id = UserId::from(&session.user.id);
                                    local_config.sessions.insert(user_id, session); 
                                    local_config.singed_in_state = Some(SignInState::SignedIn(user_id, None));
                                    let _ = local_config.write(&LocalConfig::path());
                                },
                                Err(_) => {
                                    local_config.singed_in_state = None;
                                },
                            }                            
                        }, |_| PVCSGUIMessage::None)
                    },
                }
            }
            PVCSGUIMessage::CreateWorkspace(msg) => Task::done(PVCSGUIMessage::Home(views::home::Message::CreateWorkspace(msg))),
            PVCSGUIMessage::WorkspaceRefresh(msg) => Task::done(PVCSGUIMessage::Workspace(views::workspace::Message::WorkspaceRefresh(msg))),
        }   
    }

    fn view(&self) -> Element<PVCSGUIMessage> {
        match &self.active_view {
            View::Home(home) => home.view().map(PVCSGUIMessage::Home),
            View::Workspace(workspace) => workspace.view().map(PVCSGUIMessage::Workspace),
            View::Signin(signin) => signin.view().map(PVCSGUIMessage::Signin),
        }
    }

    fn subscription(&self) -> Subscription<PVCSGUIMessage> {
        Subscription::batch(vec![
            Subscription::run(watcher::watch_local_config).map(PVCSGUIMessage::ConfigEvent),
            Subscription::run(watcher::watch_workspace).map(PVCSGUIMessage::WorkspaceEvent),
        ])        
    }
}
