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

#[derive(Debug, Clone, Default)]
pub struct Signin {
    pub email: Option<String>,
    pub password: Option<String>,
}

pub fn update(state: &mut Signin, msg: Message) -> Option<Event> {
    match msg {
        Message::EmailChange(email) => {
            state.email = Some(email);
            None           
        },
        Message::PasswordChange(password) => {
            state.password = Some(password);
            None
        },
        Message::SigninButtonPressed { email, password } => {
            Some(Event::Signin { email, password })
        },
    }
}

pub fn view(state: &Signin) -> Element<Message> {
    let title = container(
        text("PolymerVCS Login")
    ).padding(20);
    
    let email_text: Element<_> = text_input("email", state.email.as_deref().unwrap_or(""))
        .on_input(|x| Message::EmailChange(x))
        .width(Length::Fill)
        .into();

    let password_text: Element<_> = text_input("password", state.password.as_deref().unwrap_or(""))
        .on_input(|x| Message::PasswordChange(x))
        .width(Length::Fill)
        .into();

    let mut signin_button: Button<_, Theme, Renderer> = button(
        text("Sign in").align_y(Vertical::Center),
    ).padding(10)
    .into();

    if let (Some(email), Some(password)) = (&state.email, &state.password) {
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