use common::client::signin::signin;
use iced::{alignment::Vertical, widget::{button, center, column, container, text, text_input, Button}, Element, Length, Renderer, Task, Theme};

use crate::{pvcsmessage::PVCSGUIMessage, View, PVCSGUI};

#[derive(Debug, Clone)]
pub enum LoginMessage {
    EmailChange(String),
    PasswordChange(String),
    LoginButtonPressed {
        email: String,
        password: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct SigninState {
    pub email: Option<String>,
    pub password: Option<String>,
}

pub fn update(vcgui: &mut PVCSGUI, msg: LoginMessage) -> Task<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Task::none();
    };
    
    match msg {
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
        LoginMessage::LoginButtonPressed { email, password } => {
            Task::perform(async move {
                match signin(&email, &password).await {
                    Ok(_) => {},
                    Err(err) => eprintln!("{err}"),
                }
            }, |_| PVCSGUIMessage::None)
        },
    }
}

pub fn view(state: &SigninState) -> Element<PVCSGUIMessage> {
    let title = container(
        text("PolymerVCS Login")
    ).padding(20);
    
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

    if let (Some(email), Some(password)) = (&state.email, &state.password) {
        login_button = login_button.on_press(PVCSGUIMessage::Login(LoginMessage::LoginButtonPressed {
            email: email.clone(),
            password: password.clone(),
        }));
    }

    center(
        column![
            title,
            email_text,
            password_text,
            login_button,
        ]
    )
    .style(container::rounded_box)
    .padding(50.0)
    .into()
}