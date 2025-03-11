mod pvcsmessage;

mod tasks;
mod views;
mod widgets;
mod watcher;

use std::path::PathBuf;

use common::{localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace_db_path};

use iced::{font, futures::channel::mpsc::Sender, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use pvcsmessage::{PVCSGUIMessage, ViewMessage};
use tasks::{commit, createworkspace, dbquery, dbresult, server, signin, signout, view, workspace, workspacewatcher};
use views::{home::Home, signin::Signin, workspace::{Workspace, WorkspaceTabId}};
use watcher::{ConfigEvent, WorkspaceWatcherMessage};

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
    pub active_view: View,
    pub workspace_watcher: Option<Sender<WorkspaceWatcherMessage>>,
    pub in_progress_rename: Option<String>,
}

impl PVCSGUI {
    fn new() -> (Self, Task<PVCSGUIMessage>) {
        let mut new = Self {
            active_view: View::Signin(Signin::new()),
            workspace_watcher: None,
            in_progress_rename: None,
        };

        let tasks = Task::batch(vec![
            font::load(BOOTSTRAP_FONT_BYTES).map(PVCSGUIMessage::IconFontLoaded),
            new.init()
        ]);

        (new, tasks)
    } 

    fn init(&mut self) -> Task<PVCSGUIMessage> {
        let mut config = LocalConfig::read(&LocalConfig::path()).unwrap();
        use common::localconfig::localconfig::SignInState;
        
        let (active_view, tasks) = match config.sign_in_state {
            Some(ref signed_in) => match signed_in {
                SignInState::SignedIn(user_id, selected) => {
                    (
                        View::Home(Home::new( user_id.clone(), None, config.servers.clone(), selected.clone())),
                        Task::none(),
                    )
                },
                SignInState::ActiveWorkspace(user, url, dir) => {
                    if !workspace_db_path(&dir).exists() { 
                        config.sign_in_state = Some(SignInState::SignedIn(user.clone(), Some(url.clone())));
                        let _ = config.write(&LocalConfig::path());
                        return Task::none();
                    };
                    
                    let active_workspace_tab = if let View::Workspace(workspace_view) = &self.active_view { 
                        workspace_view.active_tab.clone()
                    } else {
                        WorkspaceTabId::Home
                    };

                    let (workspace, workspace_tasks) = Workspace::new(dir, url, active_workspace_tab);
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
            let msg = if let Some(SignInState::ActiveWorkspace(_, _, ref dir)) = config.sign_in_state {
                WorkspaceWatcherMessage::Enable(dir.clone())
            } else {
                WorkspaceWatcherMessage::Disable
            };

            let _ = workspace_watcher.try_send(msg);
        }

        tasks
    }

    fn title(&self) -> String { "Polymer VCS".to_owned() }

    fn update(&mut self, msg: PVCSGUIMessage) -> Task<PVCSGUIMessage> {
        match msg {
            PVCSGUIMessage::None => Task::none(),
            PVCSGUIMessage::Refresh => self.init(),
            PVCSGUIMessage::ConfigEvent(msg) => match msg {
                ConfigEvent::NotifyError(err) => {
                    eprintln!("{}", err.to_string());
                    Task::none()
                },
                ConfigEvent::Updated => {
                    Task::done(PVCSGUIMessage::Refresh)
                },
            },
            PVCSGUIMessage::Workspace(msg) => workspace::task(msg),
            PVCSGUIMessage::WorkspaceWatcherMessage(msg) => {
                if let Some(sender) = &mut self.workspace_watcher {
                    let _ = sender.try_send(msg);
                }
                Task::none()
            },
            PVCSGUIMessage::WorkspaceWatcherEvent(evt) => workspacewatcher::task(self, evt),
            PVCSGUIMessage::DbQuery(msg) => dbquery::task(msg),
            PVCSGUIMessage::DbResult(msg) => dbresult::task(self, msg),
            PVCSGUIMessage::IconFontLoaded(_) => Task::none(),
            PVCSGUIMessage::View(msg) => view::task(self, msg),
            PVCSGUIMessage::CreateWorkspace(msg) => createworkspace::task(msg),
            PVCSGUIMessage::Commit(msg) => commit::task(msg),
            PVCSGUIMessage::Signin(msg) => signin::task(msg),
            PVCSGUIMessage::Signout(msg) => signout::task(msg),
            PVCSGUIMessage::Server(msg) => server::task(msg),
        }   
    }

    fn view(&self) -> Element<PVCSGUIMessage> {
        match &self.active_view {
            View::Home(home) => home.view().map(|msg| PVCSGUIMessage::View(ViewMessage::Home(msg))),
            View::Workspace(workspace) => workspace.view().map(|msg| PVCSGUIMessage::View(ViewMessage::Workspace(msg))),
            View::Signin(signin) => signin.view().map(|msg| PVCSGUIMessage::View(ViewMessage::Signin(msg))),
        }
    }

    fn subscription(&self) -> Subscription<PVCSGUIMessage> {
        Subscription::batch(vec![
            Subscription::run(watcher::watch_local_config).map(PVCSGUIMessage::ConfigEvent),
            Subscription::run(watcher::watch_workspace).map(PVCSGUIMessage::WorkspaceWatcherEvent),
        ])        
    }
}

