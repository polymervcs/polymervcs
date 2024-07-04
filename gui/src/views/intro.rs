use std::path::PathBuf;

use common::client::createworkspace::CreateWorkspaceArgs;
use iced::{alignment::{Horizontal, Vertical}, widget::{button, column, text, Component}, Element};
use iced_aw::modal;
use native_dialog::FileDialog;

use crate::widgets::createworkspace::CreateWorkspace;


#[derive(Debug, Clone)]
pub enum Modal {
    None,
    CreateNewWorkspace
}

#[derive(Clone)]
pub enum Event {
    SetModal(Modal),
    OpenWorkspace,
    CreateNewWorkspace(CreateWorkspaceArgs),
}

pub struct Intro<Message> { 
    modal: Modal,
    on_open_workspace: Box<dyn Fn(PathBuf) -> Message>,
    on_create_workspace: Box<dyn Fn(CreateWorkspaceArgs) -> Message>,
}

impl<Message> Intro<Message> {
    pub fn new(
        on_open_workspace: impl Fn(PathBuf) -> Message + 'static,
        on_create_workspace: impl Fn(CreateWorkspaceArgs) -> Message + 'static,
    ) -> Self {
        Self { 
            on_open_workspace: Box::new(on_open_workspace),
            on_create_workspace: Box::new(on_create_workspace),

            modal: Modal::None,
        }
    }
}

impl<Message> Component<Message> for Intro<Message> {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<Message> {
        match event {
            Event::SetModal(modal) => {
                self.modal = modal;
                None
            },
            Event::OpenWorkspace => {
                let workspace_path = FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap();
                
                match workspace_path {
                    Some(workspace_path) => Some((self.on_open_workspace)(workspace_path)),
                    None => None,
                }
            }
            Event::CreateNewWorkspace(args) => {
                Some((self.on_create_workspace)(args))
            },
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let underlay: Element<_> = column![
            button(text("Open Workspace")
                .vertical_alignment(Vertical::Center),
            ).on_press(Event::OpenWorkspace),
            button(text("Create Workspace")
                .horizontal_alignment(Horizontal::Center)
            ).on_press(Event::SetModal(Modal::CreateNewWorkspace)),
        ]
        .padding(10)
        .into();

        let overlay: Option<Element<Event>> = match &self.modal {
            Modal::None => None,
            Modal::CreateNewWorkspace => Some(CreateWorkspace::new(on_create_workspace).into()),         
        };

        modal(underlay, overlay)
            .backdrop(Event::SetModal(Modal::None))
            .on_esc(Event::SetModal(Modal::None))
            .align_y(Vertical::Center)
            .into()
    }
}

impl<'a, Message> From<Intro<Message>> for Element<'a, Message>
    where Message: 'a
{
    fn from(item: Intro<Message>) -> Self {
        iced::widget::component(item)
    }
}

fn on_create_workspace(args: CreateWorkspaceArgs) -> Event {
    Event::CreateNewWorkspace(args)
}
