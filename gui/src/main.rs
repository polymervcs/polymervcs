mod pvcsmessage;

mod views;
mod widgets;
mod watcher;

use std::{path::PathBuf, sync::Arc};

use common::{blobs_dir, client::{createworkspace::create_workspace, findbranches::find_branches, signin}, db::user::UserId, db_path, get_workspace, localconfig::localconfig::{LocalConfig, SignInState}, open_workspace_db, pvcserror::PVCSError, workspace::{self, op::{addfile::add_file, deletefile::delete_file, pending::get_pending_files}}, workspace_db_path};

use iced::{font, futures::{channel::mpsc::Sender, lock::Mutex, SinkExt}, stream::{channel, try_channel}, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use notify::EventKind;
use pvcsmessage::{CreateWorkspaceMessage, DbQuery, DbResult, GetBrachesResult, GetPendingFilesResult, PVCSGUIMessage};
use views::{home::Home, signin::Signin, workspace::Workspace};
use watcher::{ConfigEvent, WorkspaceEvent};

fn main() -> Result<(), PVCSError> {
    LocalConfig::ensure_exists(&LocalConfig::path())?;

    iced::application(PVCSGUI::title, PVCSGUI::update, PVCSGUI::view)
        .subscription(PVCSGUI::subscription)
        .run_with(PVCSGUI::new)?;

    Ok(())
}

#[derive(Clone)]
pub enum View {
    Home(Home),
    Signin(Signin),
    Workspace(Workspace),
}
struct PVCSGUI {
    active_view: View,
    workspace_watcher: Option<Sender<Option<PathBuf>>>,
    workspace_lock: Arc<Mutex<bool>>,
}

impl PVCSGUI {
    fn new() -> (Self, Task<PVCSGUIMessage>) {
        let mut new = Self {
            active_view: View::Signin(Signin::new()),
            workspace_watcher: None,
            workspace_lock: Arc::new(Mutex::new(false)),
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
                    let (workspace, workspace_tasks) = Workspace::new(dir);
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

            let _ = workspace_watcher.try_send(dir.clone());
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
                    self.init()
                },
                WorkspaceEvent::NotifyError(err) => {
                    eprintln!("{}", err.to_string());
                    Task::none()
                },
                WorkspaceEvent::File(workspace_dir, file_path, event_kind) => {
                    match event_kind {
                        EventKind::Create(_) => Task::perform(async move {
                            add_file(&workspace_dir, &file_path).await
                        }, |_| PVCSGUIMessage::WorkspaceEvent(WorkspaceEvent::Refresh)),
                        // EventKind::Modify(modify_kind) => match modify_kind {
                        //     ModifyKind::Data(data_change) => todo!(),
                        //     ModifyKind::Metadata(metadata_kind) => todo!(),
                        //     ModifyKind::Name(rename_mode) => todo!(),
                        //     _ => Task::none(),
                        // },
                        EventKind::Remove(_) => Task::perform(async move {
                            delete_file(&workspace_dir, &file_path).await
                        }, |_| PVCSGUIMessage::WorkspaceEvent(WorkspaceEvent::Refresh)),
                        _ => Task::none(),
                    }
                },
                WorkspaceEvent::Refresh => {
                    self.init()
                },
            },
            PVCSGUIMessage::DbQuery(msg) => match msg {
                DbQuery::GetBraches{ workspace_dir } => {
                    let workspace_lock = self.workspace_lock.clone();
                    Task::stream(channel(1, move |mut output| async move {
                        let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetBraches(Ok(GetBrachesResult::InProgress)))).await;
                        let mut _workspace_lock = workspace_lock.lock().await;
                        let local_config = LocalConfig::read(&LocalConfig::path()).unwrap();
                        let db_path = db_path(&workspace_dir);
                        let workspace_db_path = workspace_db_path(&workspace_dir);
                        let blobs_dir = blobs_dir(&workspace_dir);
                        let result = match find_branches(&local_config, &db_path, &workspace_db_path, &blobs_dir).await {
                            Ok(branches) => PVCSGUIMessage::DbResult(DbResult::GetBraches(Ok(GetBrachesResult::GetBraches(branches)))),
                            Err(err) => PVCSGUIMessage::DbResult(DbResult::GetBraches(Err(Arc::new(err)))),
                        };
                        let _ = output.send(result).await;
                    }))
                },
                DbQuery::GetPendingFiles { workspace_dir } => {
                    let workspace_lock = self.workspace_lock.clone();
                    Task::stream(channel(1, move |mut output| async move {
                        let _ = output.send(PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Ok(GetPendingFilesResult::InProgress)))).await;
                        let mut _workspace_lock = workspace_lock.lock().await;
                        let result = match get_pending_files(&workspace_dir).await {
                            Ok(pending) => PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Ok(GetPendingFilesResult::GetPendingFiles(pending)))),
                            Err(err) => PVCSGUIMessage::DbResult(DbResult::GetPendingFiles(Err(Arc::new(err)))),
                        };
                        let _ = output.send(result).await;
                    }))
                },
            },
            PVCSGUIMessage::DbResult(msg) => match msg {
                DbResult::GetBraches(result) => {                    
                    match result {
                        Ok(get_branches_result) => {
                            let View::Workspace(workspace_view) = &mut self.active_view else {
                                return Task::none();
                            };
        
                            let event = workspace_view.update(get_branches_result.into());
                            workspace_view.task(event)
                        },
                        Err(err) => {
                            eprintln!("{}", err.to_string());
                            Task::none()
                        },
                    }
                } ,
                DbResult::GetPendingFiles(result) => {
                    match result {
                        Ok(get_pending_files_result) => {
                            let View::Workspace(workspace_view) = &mut self.active_view else {
                                return Task::none();
                            };
        
                            let event = workspace_view.update(get_pending_files_result.into());
                            workspace_view.task(event)
                        },
                        Err(err) => {
                            eprintln!("{}", err.to_string());
                            Task::none()
                        },
                    }
                },
            },
            PVCSGUIMessage::IconFontLoaded(_) => Task::none(),
            PVCSGUIMessage::Workspace(msg) => {
                let View::Workspace(workspace_view) = &mut self.active_view else {
                    return Task::none();
                };

                let event = workspace_view.update(msg);
                workspace_view.task(event)
                 
            },
            PVCSGUIMessage::Home(msg) => {
                let View::Home(home) = &mut self.active_view else {
                    return Task::none();
                };
                
                home_events(home.update(msg))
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

fn home_events(event: Option<views::home::Event>) -> Task<PVCSGUIMessage> {
    use views::home::Event;
    let Some(event) = event else {
        return Task::none();
    };
    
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
            let Ok(workspace_db) = open_workspace_db(&workspace_db_path(&dir)) else { 
                return Task::none();
            };
            let workspace = get_workspace(&workspace_db).unwrap();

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
}
