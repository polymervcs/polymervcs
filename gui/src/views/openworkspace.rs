use std::path::PathBuf;

use iced::{alignment::{Horizontal, Vertical}, widget::{button, container, text, Button, Component}, Element, Renderer, Theme};
use native_dialog::FileDialog;

#[derive(Clone)]
pub enum Event {
    OpenWorkspaceButtonPressed
}

pub struct OpenWorkspace<Message> { 
    on_open_workspace: Box<dyn Fn(PathBuf) -> Message>,
}

impl<Message> OpenWorkspace<Message> {
    pub fn new(on_open_workspace: impl Fn(PathBuf) -> Message + 'static) -> Self {
        Self { 
            on_open_workspace: Box::new(on_open_workspace)
        }
    }
}

impl<Message> Component<Message> for OpenWorkspace<Message> {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<Message> {
        match event {
            Event::OpenWorkspaceButtonPressed => {
                let workspace_path = FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap();
                
                match workspace_path {
                    Some(workspace_path) => Some((self.on_open_workspace)(workspace_path)),
                    None => None,
                }
            }
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let open_workspace_button: Button<_, Theme, Renderer> = button(
            text("Open Workspace")
                .vertical_alignment(Vertical::Center),
        )
        .on_press(Event::OpenWorkspaceButtonPressed);

        container(open_workspace_button)
            .align_x(Horizontal::Center)
            .align_y(Vertical::Center)
            .padding(10)
            .into()
    }
}

impl<'a, Message> From<OpenWorkspace<Message>> for Element<'a, Message>
    where Message: 'a
{
    fn from(item: OpenWorkspace<Message>) -> Self {
        iced::widget::component(item)
    }
}