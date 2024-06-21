use std::path::PathBuf;

use iced::{alignment::Vertical, widget::{button, column, row, text, text_input, Button, Component}, Alignment, Element, Length, Renderer, Theme};
use native_dialog::FileDialog;

use crate::vcguimessage::VCGUIMessage;

#[derive(Clone)]
pub enum Event {
    NewWorkspaceNameChanged(String),
    NewWorkspacePathChange(PathBuf),
    PathButtonPressed,
    CreateWorkspaceButtonPressed(String, PathBuf)
}

pub struct CreateWorkspace {
    new_workspace_name: Option<String>,
    new_workspace_path: Option<PathBuf>,
}

impl CreateWorkspace {
    pub fn new() -> Self {
        Self {
            new_workspace_name: None,
            new_workspace_path: None,
        }
    }
}

impl Component<VCGUIMessage> for CreateWorkspace {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<VCGUIMessage> {
        match event {
            Event::CreateWorkspaceButtonPressed(name, path) => {
                Some(VCGUIMessage::CreateWorkspace(name, path))
            },
            Event::PathButtonPressed => {
                self.new_workspace_path = FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap();
                None
            },
            Event::NewWorkspaceNameChanged(name) => {
                self.new_workspace_name = Some(name);
                None
            },
            Event::NewWorkspacePathChange(path) => {
                self.new_workspace_path = Some(path);
                None
            },
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let name_input: Element<_>  = text_input("Workspace Name", self.new_workspace_name.as_ref().unwrap_or(&"".to_owned()))
            .on_input(Event::NewWorkspaceNameChanged)
            .into();

        let path_text: Element<_> = text(self.new_workspace_path.as_ref().unwrap_or(&PathBuf::new()).to_str().unwrap())
            .width(Length::Fill)
            .into();

        let path_button: Button<_, Theme, Renderer> = button(
            text("Choose Workspace Directory")
                .vertical_alignment(Vertical::Center),
        )
        .on_press(Event::PathButtonPressed);

        let mut create_button: Button<_, Theme, Renderer>  = button(
            text("Create New Workspace")
                .vertical_alignment(Vertical::Center),
        );

        if let (Some(name), Some(path)) = (&self.new_workspace_name, &self.new_workspace_path) {
            create_button = create_button.on_press(Event::CreateWorkspaceButtonPressed(name.clone(), path.clone()));
        }

        column![
            row![path_text, path_button]
                .align_items(Alignment::Center)
                .padding(10),
            row![name_input, create_button]
                .align_items(Alignment::Center)
                .padding(10) 
        ].into()
    }
}

impl<'a> From<CreateWorkspace> for Element<'a, VCGUIMessage>
{
    fn from(item: CreateWorkspace) -> Self {
        iced::widget::component(item)
    }
}