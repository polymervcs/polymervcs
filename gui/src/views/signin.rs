use iced::{alignment::Vertical, widget::{button, center, column, container, text, text_input, Button}, Element, Length, Renderer, Theme};


#[derive(Debug, Clone)]
pub enum Message {
    EmailChange(String),
    PasswordChange(String),
    SigninButtonPressed {
        email: String,
        password: String,
    },
}

#[derive(Debug, Clone)]
pub enum Event {
    Signin { email: String, password: String, }
}

#[derive(Debug, Clone)]
pub struct Signin {
    pub email: Option<String>,
    pub password: Option<String>,
}

impl Signin {
    pub fn new() -> Self {
        Self { email: None, password: None }
    }

    pub fn update(&mut self, msg: Message) -> Option<Event> {
        match msg {
            Message::EmailChange(email) => {
                self.email = Some(email);
                None           
            },
            Message::PasswordChange(password) => {
                self.password = Some(password);
                None
            },
            Message::SigninButtonPressed { email, password } => {
                Some(Event::Signin { email, password })
            },
        }
    }
    
    pub fn view(&self) -> Element<Message> {
        let title = container(
            text("PolymerVCS Login")
        ).padding(20);
        
        let email_text: Element<_> = text_input("email", self.email.as_deref().unwrap_or(""))
            .on_input(|x| Message::EmailChange(x))
            .width(Length::Fill)
            .into();
    
        let password_text: Element<_> = text_input("password", self.password.as_deref().unwrap_or(""))
            .on_input(|x| Message::PasswordChange(x))
            .width(Length::Fill)
            .secure(true)
            .into();
    
        let mut signin_button: Button<_, Theme, Renderer> = button(
            text("Sign in").align_y(Vertical::Center),
        ).padding(10)
        .into();
    
        if let (Some(email), Some(password)) = (&self.email, &self.password) {
            signin_button = signin_button.on_press(Message::SigninButtonPressed {
                email: email.clone(),
                password: password.clone(),
            });
        }
    
        center(
            column![
                title,
                email_text,
                password_text,
                signin_button,
            ]
        )
        .style(container::rounded_box)
        .padding(50.0)
        .into()
    }
}