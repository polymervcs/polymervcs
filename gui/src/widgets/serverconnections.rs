use std::collections::HashSet;

use common::db::user::UserId;
use iced::{alignment::{Horizontal, Vertical}, widget::{button, center, column, pick_list, row, stack, text, text_input}, Element, Length};
use url::Url;

use super::{backbutton::back_button, modaloverlay::modal_overlay};

#[derive(Debug, Clone)]
pub enum Message {
    None,
    Select{ repo_url: Url },
    AddPressed,
    RemovePressed{ repo_url: Url, user_id: UserId },

    AddServerUrlChanged(String),
    AddServerUrlSubmit{ repo_url: Url },
    AddServerUrlBackButtonPressed,
}

#[derive(Debug, Clone)]
pub enum Event {
    Selected{ repo_url: Url },
    AddPressed,
    Removed{ repo_url: Url, user_id: UserId },

    AddServerUrlSubmit{ repo_url: Url, user_id: UserId,},
    AddServerUrlBack,
}

#[derive(Debug, Clone)]
pub struct ServerConnections {
    pub user_id: UserId,
    pub servers: HashSet<Url>,
    pub selected: Option<Url>,

    pub add_server_url: String,
}

impl ServerConnections {
    pub fn new(user_id: UserId, servers: HashSet<Url>, selected: Option<Url>) -> Self {
        Self {
            user_id,
            servers,
            selected,
            add_server_url: String::new(),
        }
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::None => None,
            Message::Select{ repo_url } => Some(Event::Selected { repo_url }),
            Message::AddPressed => Some(Event::AddPressed),
            Message::RemovePressed{ repo_url, user_id } => Some(Event::Removed { repo_url, user_id }),
            Message::AddServerUrlChanged(add_server_url) => {
                self.add_server_url = add_server_url;
                None
            },
            Message::AddServerUrlSubmit{ repo_url} => Some(Event::AddServerUrlSubmit{ repo_url, user_id: self.user_id }),
            Message::AddServerUrlBackButtonPressed => Some(Event::AddServerUrlBack),
        }
    }

    pub fn view(&self) -> Element<Message> {
        let list= pick_list(
            self.servers.clone().into_iter().collect::<Vec<_>>(),
            self.selected.clone(),
            |selected| Message::Select{ repo_url: selected },
        )
        .placeholder("Servers")
        .width(Length::Fill);

        let added_button = button(text("+").align_y(Vertical::Center))
            .on_press(Message::AddPressed);
        
        let removed_button = button(text("-").align_y(Vertical::Center))
            .on_press_maybe(self.selected.as_ref().map(|server_connection| Message::RemovePressed{ repo_url: server_connection.clone(), user_id: self.user_id }));

        row![
            list,
            added_button,
            removed_button,
        ]
        .into()
    }

    pub fn view_modal_overlay(&self) -> Element<Message> {
        let add_server_url: Element<_> = text_input("Server URL", &self.add_server_url)
            .on_input(Message::AddServerUrlChanged)
            .width(Length::Fill)
            .into();

        let submit_button = button(text("Submit"))
            .on_press_maybe(Url::parse(&self.add_server_url).ok().and_then(|repo_url| Some(Message::AddServerUrlSubmit { repo_url })));

        let server_connections_group = center(
            column![
                text("Add Server Connection"),
                add_server_url,
                submit_button,    
            ]
            .spacing(20)
        )
        .padding(25);

        let back_button = back_button(Message::AddServerUrlBackButtonPressed)
            .align_x(Horizontal::Left)
            .align_y(Vertical::Top)
            .padding(25);

        let overlay = stack![
            server_connections_group,
            back_button
        ]
        .into();

        modal_overlay(overlay, Message::AddServerUrlBackButtonPressed).into()
    }
}
