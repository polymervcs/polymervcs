use std::path::PathBuf;

use common::db::user::UserId;
use iced::{alignment::Vertical, widget::{button, column, row, text, text_input, Button}, Alignment, Element, Length};
use native_dialog::FileDialog;
use url::Url;

#[derive(Debug, Clone)]
pub enum Message {
    NameChange(String),
    PathButtonPressed,
    CreateButtonPressed,
}

#[derive(Debug, Clone)]
pub enum Event {
    Create{ repo_url: Url, user_id: UserId, name: String, dir: PathBuf },
}

#[derive(Debug, Clone, Default)]
pub struct CreateWorkspace {
    pub repo_url: String,
    pub user_id: UserId,
    pub name: String,
    pub dir: PathBuf,
    pub inner_view: CreateWorkspaceView,
}

#[derive(Debug, Clone, Default)]
pub enum CreateWorkspaceView {
    #[default]
    Idle,
    InProgress,
    Error(String),
    Success,
}

impl CreateWorkspace {
    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::PathButtonPressed => {
                self.dir = FileDialog::new()
                    .set_location("~")
                    .show_open_single_dir()
                    .unwrap().unwrap();
                None
            },
            Message::NameChange(name) => {
                self.name = name;                 
                None
            },
            Message::CreateButtonPressed => Some(Event::Create{
                repo_url: Url::parse(&self.repo_url).unwrap(),
                user_id: self.user_id.clone(),
                name: self.name.clone(),
                dir: self.dir.clone(),
            }),
        }
    }
    
    pub fn view(&self) -> Element<Message> {
        let repository_url_text = text(self.repo_url.to_string());
        
        let name_input: Element<_> = text_input("Workspace Name", &self.name)
            .on_input(|name| Message::NameChange(name))
            .into();
    
        let path_text = text(self.dir.to_str().unwrap())
            .width(Length::Fill);
    
        let path_button = button(
            text("Choose Workspace Directory")
                .align_y(Vertical::Center),
        )
        .on_press(Message::PathButtonPressed);
    
        let create_button: Button<_> = button(
            text("Create New Workspace").align_y(Vertical::Center),
        ).on_press_maybe(Some(Message::CreateButtonPressed));     
    
        let col = column![
            row![repository_url_text]
                .align_y(Alignment::Center)
                .padding(10),
            row![path_text, path_button]
                .align_y(Alignment::Center)
                .padding(10),
            row![name_input, create_button]
                .align_y(Alignment::Center)
                .padding(10) 
        ];
    
        let col = match &self.inner_view {
            CreateWorkspaceView::Idle => col,
            CreateWorkspaceView::InProgress => col.push(text("Creating Workspace").align_y(Vertical::Center)),
            CreateWorkspaceView::Error(err) => col.push(text(err).align_y(Vertical::Center)),
            CreateWorkspaceView::Success => col.push(text("Created Workspace Successfully").align_y(Vertical::Center)),
        };        
    
        col.into()
    }
}