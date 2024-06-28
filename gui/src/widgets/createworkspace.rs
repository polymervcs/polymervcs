use std::path::PathBuf;

use common::client::createworkspace::CreateWorkspaceArgs;
use iced::{alignment::Vertical, widget::{button, column, row, text, text_input, Button, Component}, Alignment, Element, Length, Renderer, Theme};
use native_dialog::FileDialog;
use url::Url;

#[derive(Clone)]
pub enum Event {
    NewWorkspaceNameChanged(String),
    NewWorkspacePathChange(PathBuf),
    PathButtonPressed,
    CreateWorkspaceButtonPressed(CreateWorkspaceArgs)
}

pub struct CreateWorkspace<Message> {
    new_workspace_name: Option<String>,
    new_workspace_dir: Option<PathBuf>,
    new_workspace_repo_url: Option<Url>,

    on_create_workspace: Box<dyn Fn(CreateWorkspaceArgs) -> Message>,
}

impl<Message> CreateWorkspace<Message> {
    pub fn new(on_create_workspace: impl Fn(CreateWorkspaceArgs) -> Message + 'static) -> Self {
        Self {
            new_workspace_name: None,
            new_workspace_dir: None,
            new_workspace_repo_url: None,
            on_create_workspace: Box::new(on_create_workspace)
        }
    }
}

impl<Message> Component<Message> for CreateWorkspace<Message> {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<Message> {
        match event {
            Event::CreateWorkspaceButtonPressed(args) => {
                Some((self.on_create_workspace)(args))
            },
            Event::PathButtonPressed => {
                self.new_workspace_dir = FileDialog::new()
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
                self.new_workspace_dir = Some(path);
                None
            },
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let name_input: Element<_>  = text_input("Workspace Name", self.new_workspace_name.as_ref().unwrap_or(&"".to_owned()))
            .on_input(Event::NewWorkspaceNameChanged)
            .into();

        let path_text: Element<_> = text(self.new_workspace_dir.as_ref().unwrap_or(&PathBuf::new()).to_str().unwrap())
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

        if let (Some(name), Some(dir), Some(repo_url)) = (&self.new_workspace_name, &self.new_workspace_dir, &self.new_workspace_repo_url) {
            let args = CreateWorkspaceArgs{ name: name.clone(), repo_url: repo_url.clone(), dir: dir.clone() };
            create_button = create_button.on_press(Event::CreateWorkspaceButtonPressed(args));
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

impl<'a, Message> From<CreateWorkspace<Message>> for Element<'a, Message>
    where Message: 'a
{
    fn from(component: CreateWorkspace<Message>) -> Self {
        iced::widget::component(component)
    }
}
