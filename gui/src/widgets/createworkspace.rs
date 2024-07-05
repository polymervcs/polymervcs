use std::path::PathBuf;

use common::{client::createworkspace::CreateWorkspaceArgs, localconfig::serverconnection::ServerConnection};
use iced::{alignment::Vertical, widget::{button, column, row, text, text_input, Button, Component}, Alignment, Element, Length, Renderer, Theme};
use native_dialog::FileDialog;

#[derive(Clone)]
pub enum Event {
    NameChanged(String),
    PathChange(PathBuf),
    PathButtonPressed,
    CreateWorkspaceButtonPressed(CreateWorkspaceArgs)
}

pub struct CreateWorkspace<Message> {
    name: Option<String>,
    dir: Option<PathBuf>,

    server_connection: ServerConnection,
    on_create_workspace: Box<dyn Fn(CreateWorkspaceArgs) -> Message>,
}

impl<Message> CreateWorkspace<Message> {
    pub fn new(
        server_connection: ServerConnection,
        on_create_workspace: impl Fn(CreateWorkspaceArgs) -> Message + 'static
    ) -> Self {
        Self {
            name: None,
            dir: None,
            server_connection,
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
                self.dir = FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap();
                None
            },
            Event::NameChanged(name) => {
                self.name = Some(name);
                None
            },
            Event::PathChange(path) => {
                self.dir = Some(path);
                None
            },
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let repository_url_text: Element<_>  = text(self.server_connection.server_url.to_string()).into();
        
        let name_input: Element<_>  = text_input("Workspace Name", self.name.as_ref().unwrap_or(&"".to_owned()))
            .on_input(Event::NameChanged)
            .into();

        let path_text: Element<_> = text(self.dir.as_ref().unwrap_or(&PathBuf::new()).to_str().unwrap())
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

        if let (Some(name), Some(dir)) = (&self.name, &self.dir) {
            let args = CreateWorkspaceArgs{ name: name.clone(), repo_url: self.server_connection.server_url.clone(), dir: dir.clone() };
            create_button = create_button.on_press(Event::CreateWorkspaceButtonPressed(args));          
        }

        column![
            row![repository_url_text]
                .align_items(Alignment::Center)
                .padding(10),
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
