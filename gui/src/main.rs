mod pvcsmessage;

mod tasks;
mod views;
mod widgets;
mod watcher;

use std::sync::Arc;

use common::{localconfig::localconfig::LocalConfig, pvcserror::PVCSError, workspace_workspace_db_path};

use iced::{font, futures::{channel::mpsc::Sender, lock::Mutex}, Element, Subscription, Task};
use iced_fonts::BOOTSTRAP_FONT_BYTES;
use pvcsmessage::{PVCSGUIMessage, ViewMessage};
use relative_path::RelativePathBuf;
use tasks::{commit, createworkspace, dbquery, dbresult, server, signin, signout, view, workspace, workspacewatcher};
use views::{home::Home, signin::Signin, workspace::Workspace};
use watcher::ConfigEvent;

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
    pub workspace_watcher: Option<Sender<Option<RelativePathBuf>>>,
    pub workspace_lock: Arc<Mutex<bool>>,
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
                    if !workspace_workspace_db_path(&dir).to_path("").exists() { 
                        config.sign_in_state = Some(SignInState::SignedIn(user.clone(), Some(url.clone())));
                        let _ = config.write(&LocalConfig::path());
                        return Task::none();
                    };
                    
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
            let dir = if let Some(SignInState::ActiveWorkspace(_, _, ref dir)) = config.sign_in_state {
                Some(dir.clone())
            } else {
                None
            };

            let _ = workspace_watcher.try_send(dir.clone());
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
            PVCSGUIMessage::WorkspaceWatcher(msg) => workspacewatcher::task(self, msg),
            PVCSGUIMessage::DbQuery(msg) => dbquery::task(self, msg),
            PVCSGUIMessage::DbResult(msg) => dbresult::task(self, msg),
            PVCSGUIMessage::IconFontLoaded(_) => Task::none(),
            PVCSGUIMessage::View(msg) => view::task(self, msg),
            PVCSGUIMessage::CreateWorkspace(msg) => createworkspace::task(msg),
            PVCSGUIMessage::Commit(msg) => commit::task(self, msg),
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
            Subscription::run(watcher::watch_workspace).map(PVCSGUIMessage::WorkspaceWatcher),
        ])        
    }
}

