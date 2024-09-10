use common::client::signin::signin;
use iced::{alignment::Vertical, widget::{button, column, text, text_input, Button}, Command, Element, Length, Renderer, Theme};
use url::Url;

use crate::{pvcsmessage::PVCSGUIMessage, View, VCGUI};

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

#[derive(Debug, Clone)]
pub struct LoginState {
    pub server_url: Option<String>,
    pub email: Option<String>,
    pub password: Option<String>,
}

pub fn update(vcgui: &mut VCGUI, msg: LoginMessage) -> Command<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Command::none();
    };
    
    match msg {
        LoginMessage::ServerUrlChange(server_url) => {
            let mut home_state = home_state.clone();
            home_state.login_state.server_url = Some(server_url);
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        LoginMessage::EmailChange(email) => {
            let mut home_state = home_state.clone();
            home_state.login_state.email = Some(email);
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        LoginMessage::PasswordChange(password) => {
            let mut home_state = home_state.clone();
            home_state.login_state.password = Some(password);
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        LoginMessage::LoginButtonPressed { server_url, email, password } => {
            Command::perform(async move {
                match signin(&server_url, &email, &password).await {
                    Ok(_) => {},
                    Err(err) => eprintln!("{err}"),
                }
            }, |_| PVCSGUIMessage::None)
        },
    }
}

pub fn view(state: &LoginState) -> Element<'static, PVCSGUIMessage> {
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
        text("Login")
            .vertical_alignment(Vertical::Center),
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