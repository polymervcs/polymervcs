use iced::{alignment::Vertical, widget::{button, column, row, text, text_input}, Task, Element};

#[derive(Debug, Clone)]
pub enum Message {
    CommentChanged(String),
    Refresh,
    Commit,
}

#[derive(Debug, Clone)]
pub enum Event {
    Refresh,
    Commit,
}

#[derive(Debug, Clone)]
pub struct PendingChanges {
    pub comment: String,
}

impl PendingChanges {
    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::CommentChanged(comment) => {
                self.comment = comment;
                None
            },
            Message::Refresh => Some(Event::Refresh),
            Message::Commit => Some(Event::Commit),   
        }
    }

    pub fn view(&self) -> Element<Message> {
        let refresh_button = button(text("Refresh").align_y(Vertical::Center))
            .on_press(Message::Refresh);
        
        let commit_button = button(text("Commit").align_y(Vertical::Center))
            .on_press(Message::Commit);

        let comment_input: Element<_> = text_input("Comment", &self.comment)
            .on_input(|name| Message::CommentChanged(name))
            .into();
        
        column![
            row![
                refresh_button, commit_button
            ],
            comment_input
        ]
        .padding(10)
        .into()
    }
}