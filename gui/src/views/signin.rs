use iced::{alignment::Vertical, widget::{button, center, column, container, row, text, text_input, Button}, Element, Length, Renderer, Task, Theme};
use iced_fonts::Bootstrap;

use crate::pvcsmessage::{PVCSGUIMessage, SignInMessage, SignOutMessage};


#[derive(Debug, Clone)]
pub enum Message {
    EmailChange(String),
    PasswordChange(String),
    SecurePasswordButtonPressed,
    SignInMessage(SignInMessage),
    SignOutMessage(SignOutMessage),
}

#[derive(Debug, Clone)]
pub struct Signin {
    pub secure_password: bool,
    pub email: Option<String>,
    pub password: Option<String>,
}

impl Signin {
    pub fn new() -> Self {
        Self { secure_password: true, email: None, password: None }
    }

    pub fn update(&mut self, msg: Message) -> Task<PVCSGUIMessage> {
        match msg {
            Message::EmailChange(email) => {
                self.email = Some(email);
                Task::none()    
            },
            Message::PasswordChange(password) => {
                self.password = Some(password);
                Task::none()  
            },
            Message::SecurePasswordButtonPressed => {
                self.secure_password = !self.secure_password;
                Task::none()  
            },
            Message::SignInMessage(msg) => {
                self.secure_password = true;
                match msg {
                    SignInMessage::SignIn { email: _, password: _ } => Task::done(PVCSGUIMessage::Signin(msg)),
                    SignInMessage::InProgress => Task::none(),
                    SignInMessage::Result(_) => Task::none(),
                }
            },
            Message::SignOutMessage(msg) => match msg {
                SignOutMessage::SignOut{ workspace_dir: _} => Task::none(),
                SignOutMessage::InProgress => Task::none(),
                SignOutMessage::Result(_) => Task::none(),
            }
        }
    }
    
    pub fn view(&self) -> Element<Message> {
        let secure_password_icon = match self.secure_password {
            true => Bootstrap::EyeFill.to_string(),
            false => Bootstrap::EyeSlashFill.to_string(),
        };

        let title = container(
            text("PolymerVCS Login")
        ).padding(20);
        
        let email_text: Element<_> = text_input("email", self.email.as_deref().unwrap_or(""))
            .on_input(|x| Message::EmailChange(x))
            .width(Length::Fill)
            .into();
    
        let password_row: Element<_> = row![
            text_input("password", self.password.as_deref().unwrap_or(""))
                .on_input(|x| Message::PasswordChange(x))
                .width(Length::Fill)
                .secure(self.secure_password),
            button(text(secure_password_icon).font(iced_fonts::BOOTSTRAP_FONT).align_y(Vertical::Center))
                .on_press(Message::SecurePasswordButtonPressed),
        ]
        .into();

    
        let mut signin_button: Button<_, Theme, Renderer> = button(
            text("Sign in").align_y(Vertical::Center),
        ).padding(10)
        .into();
    
        if let (Some(email), Some(password)) = (&self.email, &self.password) {
            signin_button = signin_button.on_press(Message::SignInMessage(SignInMessage::SignIn { email: email.clone(), password: password.clone() }));
        }
    
        center(
            column![
                title,
                email_text,
                password_row,
                signin_button,
            ]
        )
        .padding(50.0)
        .into()
    }
}