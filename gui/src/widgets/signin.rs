use common::client::signin::signin;
use iced::{alignment::Vertical, widget::{button, column, text, text_input, Button}, Task, Element, Length, Renderer, Theme};
use url::Url;

use crate::{pvcsmessage::PVCSGUIMessage, View, PVCSGUI};

#[derive(Debug, Clone)]
pub enum LoginMessage {
    ServerUrlChange(String),
    EmailChange(String),
    PasswordChange(String),
    LoginButtonPressed {
        server_url: Url,
        email: String,
        password: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct SigninState {
    pub server_url: Option<String>,
    pub email: Option<String>,
    pub password: Option<String>,
}

pub fn update(vcgui: &mut PVCSGUI, msg: LoginMessage) -> Task<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Task::none();
    };
    
    match msg {
        LoginMessage::ServerUrlChange(server_url) => {
            let mut home_state = home_state.clone();
            home_state.signin_state.server_url = Some(server_url);
            vcgui.active_view = View::Home(home_state);
            Task::none()
        },
        LoginMessage::EmailChange(email) => {
            let mut home_state = home_state.clone();
            home_state.signin_state.email = Some(email);
            vcgui.active_view = View::Home(home_state);
            Task::none()
        },
        LoginMessage::PasswordChange(password) => {
            let mut home_state = home_state.clone();
            home_state.signin_state.password = Some(password);
            vcgui.active_view = View::Home(home_state);
            Task::none()
        },
        LoginMessage::LoginButtonPressed { server_url, email, password } => {
            Task::perform(async move {
                match signin(&server_url, &email, &password).await {
                    Ok(_) => {},
                    Err(err) => eprintln!("{err}"),
                }
            }, |_| PVCSGUIMessage::None)
        },
    }
}

pub fn view(state: &SigninState) -> Element<PVCSGUIMessage> {
    let server_url = match &state.server_url {
        Some(server_url) => server_url.to_string(),
        None => "".to_owned(),
    };

    let server_url_text: Element<_>  = text_input("Server URL", &server_url)
        .on_input(|x| PVCSGUIMessage::Login(LoginMessage::ServerUrlChange(x)))
        .width(Length::Fill)
        .into();

    let email_text: Element<_> = text_input("email", state.email.as_deref().unwrap_or(""))
        .on_input(|x| PVCSGUIMessage::Login(LoginMessage::EmailChange(x)))
        .width(Length::Fill)
        .into();

    let password_text: Element<_> = text_input("password", state.password.as_deref().unwrap_or(""))
        .on_input(|x| PVCSGUIMessage::Login(LoginMessage::PasswordChange(x)))
        .width(Length::Fill)
        .into();

    let mut login_button: Button<_, Theme, Renderer> = button(
        text("Login").align_y(Vertical::Center),
    ).into();

    if let (Some(server_url), Some(email), Some(password)) = (&state.server_url, &state.email, &state.password) {
        if let Ok(server_url) = Url::parse(&server_url) {
            login_button = login_button.on_press(PVCSGUIMessage::Login(LoginMessage::LoginButtonPressed {
                server_url: server_url.clone(), 
                email: email.clone(),
                password: password.clone(),
            }));
        }
    }

    column![
        server_url_text,
        email_text,
        password_text,
        login_button,
    ].into()
}