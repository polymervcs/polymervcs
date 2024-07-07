use iced::{alignment::Vertical, widget::{button, column, text, text_input, Button}, Element, Length, Renderer, Theme};
use url::Url;

use crate::vcguimessage::{LoginMessage, VCGUIMessage};

#[derive(Debug, Clone)]
pub struct LoginState {
    pub repository_url: Option<String>,
    pub email: Option<String>,
    pub password: Option<String>,
}

pub fn login(state: LoginState) -> Element<'static, VCGUIMessage> {
    let repository_url = match &state.repository_url {
        Some(repository_url) => repository_url.to_string(),
        None => "".to_owned(),
    };

    let repository_url_text: Element<_>  = text_input("Repository URL", &repository_url)
        .on_input(|x| VCGUIMessage::Login(LoginMessage::RepositoryUrlChange(x)))
        .width(Length::Fill)
        .into();

    let email_text: Element<_> = text_input("email", state.email.as_deref().unwrap_or(""))
        .on_input(|x| VCGUIMessage::Login(LoginMessage::EmailChange(x)))
        .width(Length::Fill)
        .into();

    let password_text: Element<_> = text_input("password", state.password.as_deref().unwrap_or(""))
        .on_input(|x| VCGUIMessage::Login(LoginMessage::PassowrdChange(x)))
        .width(Length::Fill)
        .into();

    let mut login_button: Button<_, Theme, Renderer> = button(
        text("Login")
            .vertical_alignment(Vertical::Center),
    ).into();

    if let (Some(repository_url), Some(email), Some(password)) = (&state.repository_url, &state.email, &state.password) {
        if let Ok(repository_url) = Url::parse(&repository_url) {
            login_button = login_button.on_press(VCGUIMessage::Login(LoginMessage::LoginButtonPressed {
                repository_url: repository_url.clone(), 
                email: email.clone(),
                password: password.clone(),
            }));
        }
    }

    column![
        repository_url_text,
        email_text,
        password_text,
        login_button,
    ].into()
}