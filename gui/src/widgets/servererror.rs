use iced::{alignment::{Horizontal, Vertical}, widget::{button, center, column, row, stack, text, Space}, Alignment, Element, Length, Padding};
use iced_fonts::Bootstrap;
use url::Url;

use super::{backbutton::back_button, modaloverlay::modal_overlay};

#[derive(Debug, Clone)]
pub enum Message {
    RefreshButtonPressed,
    CloseWorkspaceButtonPressed,
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh,
    CloseWorkspace,
}

#[derive(Clone)]
pub struct ServerError {
    repo_url: Url
}

impl ServerError {
    pub fn new(repo_url: &Url) -> Self {
        Self { 
            repo_url: repo_url.clone(),
        }
    }

    pub fn update(&self, msg: Message) -> Option<Event>{
        match msg {
            Message::RefreshButtonPressed => Some(Event::Refresh),
            Message::CloseWorkspaceButtonPressed => Some(Event::CloseWorkspace),
        }
    }

    pub fn view_modal(&self) -> Element<Message> {        
        let server_error_group = center(column![
            row![
                Space::with_width(Length::Fill),
                text(format!("Could not connect to {}", self.repo_url.to_string())).width(Length::Shrink),
                Space::with_width(Length::Fill),
            ],
            row![
                Space::with_width(Length::FillPortion(3)),
                button(text("Refresh")        .align_x(Alignment::Center)).on_press(Message::RefreshButtonPressed)       .width(Length::FillPortion(2)),
                button(text("Close Workspace").align_x(Alignment::Center)).on_press(Message::CloseWorkspaceButtonPressed).width(Length::FillPortion(2)),
                Space::with_width(Length::FillPortion(3)),
            ].spacing(25),
        ].spacing(25)).into();
    
        modal_overlay(server_error_group, Message::RefreshButtonPressed)
    }
}
