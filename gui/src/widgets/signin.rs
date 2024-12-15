use common::{client::signin::signin, db::user::UserId, localconfig::localconfig::LocalConfig};
use iced::{alignment::Vertical, widget::{button, center, column, container, text, text_input, Button}, Element, Length, Renderer, Task, Theme};

use crate::{pvcsmessage::PVCSGUIMessage, View, PVCSGUI};

#[derive(Debug, Clone)]
pub enum SigninMessage {
    EmailChange(String),
    PasswordChange(String),
    SigninButtonPressed {
        email: String,
        password: String,
    },
}

#[derive(Debug, Clone, Default)]
pub struct SigninState {
    pub email: Option<String>,
    pub password: Option<String>,
}

pub fn update(vcgui: &mut PVCSGUI, msg: SigninMessage) -> Task<PVCSGUIMessage> {
    let View::Home(home_state) = &vcgui.active_view else {
        return Task::none();
    };
    
    match msg {
        SigninMessage::EmailChange(email) => {
            let mut home_state = home_state.clone();
            home_state.signin_state.email = Some(email);
            vcgui.active_view = View::Home(home_state);
            Task::none()
        },
        SigninMessage::PasswordChange(password) => {
            let mut home_state = home_state.clone();
            home_state.signin_state.password = Some(password);
            vcgui.active_view = View::Home(home_state);
            Task::none()
        },
        SigninMessage::SigninButtonPressed { email, password } => {
            Task::perform(async move {
                println!("Signing in");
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
        .on_input(|x| PVCSGUIMessage::Signin(SigninMessage::EmailChange(x)))
        .width(Length::Fill)
        .into();

    let password_text: Element<_> = text_input("password", state.password.as_deref().unwrap_or(""))
        .on_input(|x| PVCSGUIMessage::Signin(SigninMessage::PasswordChange(x)))
        .width(Length::Fill)
        .into();

    let mut signin_button: Button<_, Theme, Renderer> = button(
        text("Sign in").align_y(Vertical::Center),
    ).padding(10)
    .into();

    if let (Some(email), Some(password)) = (&state.email, &state.password) {
        signin_button = signin_button.on_press(PVCSGUIMessage::Signin(SigninMessage::SigninButtonPressed {
            email: email.clone(),
            password: password.clone(),
        }));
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