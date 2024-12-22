use std::path::PathBuf;

use common::db::user::UserId;
use iced::{alignment::{Horizontal, Vertical}, widget::{button, center, column, container, mouse_area, opaque, row, stack, text, text_input, Button}, Alignment, Element, Length};
use iced_fonts::{bootstrap, Bootstrap};
use url::Url;

use super::backbutton::back_button;

#[derive(Debug, Clone)]
pub enum Message {
    NameChange(String),
    PathButtonPressed,
    CreateButtonPressed,
    BackButtonPressed,
}

#[derive(Debug, Clone)]
pub enum Event {
    Create{ repo_url: Url, user_id: UserId, name: String, dir: PathBuf },
    Back,
}

#[derive(Debug, Clone)]
pub struct CreateWorkspace {
    pub user_id: UserId,
    
    pub inner_view: Option<CreateWorkspaceView>,
    pub repo_url: Option<Url>,
    pub name: String,
    pub dir: PathBuf,
}

#[derive(Debug, Clone)]
pub enum CreateWorkspaceView {
    InProgress,
    Error(String),
    Success,
}

impl CreateWorkspace {
    pub fn new(user_id: UserId) -> Self {
        Self {
            user_id,

            inner_view: None,
            repo_url: None,
            name: String::new(),
            dir: PathBuf::new(),
        }
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::PathButtonPressed => {
                self.dir = rfd::FileDialog::new()
                    .set_directory("~")
                    .set_title("Choose a Workspace directory")
                    .pick_folder()
                    .unwrap();
                None
            },
            Message::NameChange(name) => {
                self.name = name;                 
                None
            },
            Message::CreateButtonPressed => {
                let Some(repo_url) = self.repo_url.clone() else {
                    return None;
                };

                Some(Event::Create{
                    repo_url,
                    user_id: self.user_id.clone(),
                    name: self.name.clone(),
                    dir: self.dir.clone(),
                })
            },
            Message::BackButtonPressed => Some(Event::Back)
        }
    }
    
    pub fn view_modal(&self) -> Element<Message> {
        let repository_url_text = text(self.repo_url.as_ref().and_then(|url| Some(url.to_string())).unwrap_or_default());


        let name_input: Element<_> = text_input("Workspace Name", &self.name)
            .on_input(|name| Message::NameChange(name))
            .into();
    
        let path_text = text(self.dir.to_str().unwrap())
            .width(Length::Fill);
    
        let path_button = button(
            row![
                text("Choose Workspace Directory").align_y(Vertical::Center),
                text(bootstrap::Bootstrap::FoldertwoOpen.to_string()).align_y(Vertical::Center).font(iced_fonts::BOOTSTRAP_FONT),
            ].spacing(5),
        )
        .on_press(Message::PathButtonPressed);
    
        let create_button: Button<_> = button(
            text("Create New Workspace").align_y(Vertical::Center),
        ).on_press_maybe(Some(Message::CreateButtonPressed));     

        let create_workspace_group = center(
            column![
                row![repository_url_text]
                    .align_y(Alignment::Center)
                    .padding(10),
                row![path_text, path_button]
                    .align_y(Alignment::Center)
                    .padding(10),
                row![name_input, create_button]
                    .align_y(Alignment::Center)
                    .padding(10) 
            ]
                .push_maybe(self.inner_view.as_ref().and_then(|inner_view| match inner_view {
                    CreateWorkspaceView::InProgress => Some(text("Creating Workspace").align_y(Vertical::Center)),
                    CreateWorkspaceView::Error(err) => Some(text(err).align_y(Vertical::Center)),
                    CreateWorkspaceView::Success => Some(text("Created Workspace Successfully").align_y(Vertical::Center)),
                }))  
        );

        opaque(
            mouse_area( // Used to click out of modal
                center(opaque(
                    stack![
                        create_workspace_group
                            .style(container::rounded_box)
                            .padding(50.0),
                        back_button(Message::BackButtonPressed)
                            .align_x(Horizontal::Left)
                            .align_y(Vertical::Top)
                            .padding(20),
                    ]
                ))
            ).on_press(Message::BackButtonPressed)
        ).into()
    }
}