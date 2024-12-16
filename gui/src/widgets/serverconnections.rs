use common::db::user::UserId;
use iced::{alignment::Vertical, widget::{button, center, column, container, pick_list, row, text, text_input}, Element, Length};
use url::Url;

#[derive(Debug, Clone)]
pub enum Message {
    Select{ repo_url: Url, user_id: UserId },
    AddPressed,
    RemovePressed{ repo_url: Url, user_id: UserId },

    AddServerUrlChanged(String),
    AddServerUrlSubmit,
}

#[derive(Debug, Clone)]
pub enum Event {
    Selected{ repo_url: Url, user_id: UserId },
    AddPressed,
    Removed{ repo_url: Url, user_id: UserId },

    AddServerUrlSubmit(String),
}

#[derive(Debug, Clone, Default)]
pub struct ServerConnections {
    pub user_id: UserId,
    pub selections: Vec<Url>,
    pub selected: Option<Url>,

    pub add_server_url: String,
}

impl ServerConnections {
    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::Select{ repo_url, user_id } => Some(Event::Selected { repo_url, user_id }),
            Message::AddPressed => Some(Event::AddPressed),
            Message::RemovePressed{ repo_url, user_id } => Some(Event::Removed { repo_url, user_id }),
            Message::AddServerUrlChanged(add_server_url) => {
                self.add_server_url = add_server_url;
                None
            },
            Message::AddServerUrlSubmit => Some(Event::AddServerUrlSubmit(self.add_server_url.clone())),
        }
    }

    pub fn view(&self) -> Element<Message> {    
        let list: Element<_> = pick_list(
            self.selections.clone(), 
            self.selected.clone(),
            |selected| Message::Select{ repo_url: selected, user_id: self.user_id })
            .placeholder("Servers")
            .width(Length::Fill)
            .into();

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

    pub fn view_modal(&self) -> Element<Message> {
        let add_server_url: Element<_> = text_input("Server URL", &self.add_server_url)
            .on_input(Message::AddServerUrlChanged)
            .width(Length::Fill)
            .into();

        let submit_button = button(text("Submit"));
        
        center(
            column![
                text("Add Server Connection"),
                add_server_url,
                submit_button,
            ]
        )
        .style(container::rounded_box)
        .padding(50.0)
        .into()
    }
}
