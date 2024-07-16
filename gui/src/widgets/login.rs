use common::{client::login::login, localconfig::{localconfig, serverconnection}};
use iced::{alignment::Vertical, widget::{button, column, text, text_input, Button}, Command, Element, Length, Renderer, Theme};
use url::Url;

use crate::{pvcsmessage::PVCSGUIMessage, View, VCGUI};

#[derive(Debug, Clone)]
pub enum LoginMessage {
    RepositoryUrlChange(String),
    EmailChange(String),
    PassowrdChange(String),
    LoginButtonPressed {
        repository_url: Url,
        email: String,
        password: String,
    },
}

#[derive(Debug, Clone)]
pub struct LoginState {
    pub repository_url: Option<String>,
    pub email: Option<String>,
    pub password: Option<String>,
}

pub fn update(vcgui: &mut VCGUI, msg: LoginMessage) -> Command<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Command::none();
    };
    
    match msg {
        LoginMessage::RepositoryUrlChange(repository_url) => {
            let mut home_state = home_state.clone();
            home_state.login_state.repository_url = Some(repository_url);
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        LoginMessage::EmailChange(email) => {
            let mut home_state = home_state.clone();
            home_state.login_state.email = Some(email);
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        LoginMessage::PassowrdChange(password) => {
            let mut home_state = home_state.clone();
            home_state.login_state.password = Some(password);
            vcgui.active_view = View::Home(home_state);
            Command::none()
        },
        LoginMessage::LoginButtonPressed { repository_url, email, password } => {
            Command::perform(async move {
                if let Err(err) = login(&repository_url, &email, &password).await {
                    eprintln!("{:?}", err);
                }

                let server_connection = serverconnection::ServerConnection{ server_url: repository_url, email };

                let mut config = localconfig::read(&localconfig::path()).unwrap();
                config.server_connections.insert(server_connection.clone());
                config.last_server_connection = Some(server_connection);
                let _ = localconfig::write(&localconfig::path(), &config);

            }, |_| PVCSGUIMessage::None)
        },
    }
}

pub fn view(state: &LoginState) -> Element<'static, PVCSGUIMessage> {
    let repository_url = match &state.repository_url {
        Some(repository_url) => repository_url.to_string(),
        None => "".to_owned(),
    };

    let repository_url_text: Element<_>  = text_input("Repository URL", &repository_url)
        .on_input(|x| PVCSGUIMessage::Login(LoginMessage::RepositoryUrlChange(x)))
        .width(Length::Fill)
        .into();

    let email_text: Element<_> = text_input("email", state.email.as_deref().unwrap_or(""))
        .on_input(|x| PVCSGUIMessage::Login(LoginMessage::EmailChange(x)))
        .width(Length::Fill)
        .into();

    let password_text: Element<_> = text_input("password", state.password.as_deref().unwrap_or(""))
        .on_input(|x| PVCSGUIMessage::Login(LoginMessage::PassowrdChange(x)))
        .width(Length::Fill)
        .into();

    let mut login_button: Button<_, Theme, Renderer> = button(
        text("Login")
            .vertical_alignment(Vertical::Center),
    ).into();

    if let (Some(repository_url), Some(email), Some(password)) = (&state.repository_url, &state.email, &state.password) {
        if let Ok(repository_url) = Url::parse(&repository_url) {
            login_button = login_button.on_press(PVCSGUIMessage::Login(LoginMessage::LoginButtonPressed {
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