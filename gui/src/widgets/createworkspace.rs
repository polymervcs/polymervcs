use std::path::PathBuf;

use common::db::user::UserId;
use iced::{alignment::{Horizontal, Vertical}, widget::{button, center, column, row, stack, text, text_input, Button}, Alignment, Element, Length};
use iced_fonts::bootstrap;
use path_slash::PathBufExt;
use url::Url;

use crate::pvcsmessage::CreateWorkspaceMessage;

use super::{backbutton::back_button, modaloverlay::modal_overlay};

#[derive(Debug, Clone)]
pub enum Message {
    NameChange(String),
    CreateWorkspace(CreateWorkspaceMessage),
    PathButtonPressed,
    CreateButtonPressed,
    BackButtonPressed,
}

#[derive(Debug, Clone)]
pub enum Event {
    CreateWorkspace{ repo_url: Url, user_id: UserId, name: String, dir: PathBuf },
    Back,
}

#[derive(Debug, Clone)]
pub struct CreateWorkspace {
    pub user_id: UserId,
    pub repo_url: Option<Url>,
    
    pub inner_view: Option<CreateWorkspaceView>,
    pub name: String,
    pub dir: Option<PathBuf>,
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceView {
    InProgress,
    Error(String),
    Success,
}

impl CreateWorkspace {
    pub fn new(repo_url: Option<Url>, user_id: UserId) -> Self {
        Self {
            user_id,
            repo_url,

            inner_view: None,
            name: String::new(),
            dir: None,
        }
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::PathButtonPressed => {
                self.dir = rfd::FileDialog::new()
                    .set_directory("~")
                    .set_title("Choose a Workspace directory")
                    .pick_folder()
                    .and_then(|path| Some(PathBuf::from(String::from(path.to_slash_lossy().to_owned()))));
                None
            },
            Message::NameChange(name) => {
                self.name = name;                 
                None
            },
            Message::CreateButtonPressed => {
                let (Some(repo_url), Some(dir)) = (self.repo_url.clone(), self.dir.clone()) else {
                    return None;
                };

                Some(Event::CreateWorkspace{
                    repo_url,
                    user_id: self.user_id.clone(),
                    name: self.name.clone(),
                    dir,
                })
            },
            Message::BackButtonPressed => Some(Event::Back),
            Message::CreateWorkspace(create_workspace) => match create_workspace {
                CreateWorkspaceMessage::CreateWorkspace { repo_url: _, user_id: _, name: _, dir: _ } => None,
                CreateWorkspaceMessage::InProgress => {
                    self.inner_view = Some(CreateWorkspaceView::InProgress);
                    None
                },
                CreateWorkspaceMessage::Result(result) => match result {
                    Ok(_) => None,
                    Err(err) => {
                        self.inner_view = Some(CreateWorkspaceView::Error(err.to_string()));
                        None
                    },
                },
            },
        }
    }
    
    pub fn view_modal_overlay(&self) -> Element<Message> {
        let repository_url_text = text(
            format!("Repository: {}", self.repo_url.as_ref().and_then(|url| Some(url.to_string())).unwrap_or_default())
        );

        let name_input: Element<_> = text_input("Workspace Name", &self.name)
            .on_input(|name| Message::NameChange(name))
            .into();
    
        let path_text = text(
            self.dir.as_ref().and_then(|dir| Some(dir.to_str().unwrap())).unwrap_or_default()
        ).width(Length::Fill);
    
        let path_button = button(
            row![
                text("Choose Workspace Directory").align_y(Vertical::Center),
                text(bootstrap::Bootstrap::FoldertwoOpen.to_string()).align_y(Vertical::Center).font(iced_fonts::BOOTSTRAP_FONT),
            ].spacing(5),
        )
        .on_press(Message::PathButtonPressed);
    
        let create_button: Button<_> = button(
            text("Create New Workspace").align_y(Vertical::Center),
        ).on_press_maybe(self.repo_url.as_ref().and_then(|_| self.dir.as_ref().and_then(|_| Some(Message::CreateButtonPressed))));     

        let final_path = self.dir.as_ref().and_then(|dir|
            match self.name.is_empty() {
                true => None,
                false => Some(
                    text(format!("Worspace Dir: {:?}", PathBuf::from(String::from(dir.join(&self.name).to_slash_lossy().to_owned()))))
                        .width(Length::Fill)
                ),
            }
        );

        let create_button_group = final_path.and_then(|final_path| {
            Some( row![final_path, create_button].align_y(Alignment::Center).padding(10))
        });

        let create_workspace_group = center(
            column![
                repository_url_text,
                row![path_text, path_button]
                    .align_y(Alignment::Center),
                name_input, 
            ]
            .push_maybe(create_button_group)
            .push_maybe(self.inner_view.as_ref().and_then(|inner_view| match inner_view {
                CreateWorkspaceView::InProgress => Some(text("Creating Workspace").align_y(Vertical::Center)),
                CreateWorkspaceView::Error(err) => Some(text(err).align_y(Vertical::Center)),
                CreateWorkspaceView::Success => Some(text("Created Workspace Successfully").align_y(Vertical::Center)),
            }))
        )
        .padding(25);

        let back_button = back_button(Message::BackButtonPressed)
            .align_x(Horizontal::Left)
            .align_y(Vertical::Top)
            .padding(25);

        let overlay = stack![
            create_workspace_group,
            back_button,
        ]
        .into();

        modal_overlay(overlay, Message::BackButtonPressed)
    }
}