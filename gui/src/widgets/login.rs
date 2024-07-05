use iced::{alignment::Vertical, widget::{button, column, text, text_input, Button, Component}, Element, Length, Renderer, Theme};
use url::Url;

#[derive(Clone)]
pub enum Event {
    RepositoryUrlChanged(String),
    EmailChanged(String),
    PasswordChanged(String),
    LoginButtonPressed(Url, String, String)
}

pub struct Login<Message> {
    repository_url: Option<String>,
    email: Option<String>,
    password: Option<String>,

    on_login: Box<dyn Fn(Url, String, String) -> Message>,
}

impl<Message> Login<Message> {
    pub fn new(on_login: impl Fn(Url, String, String) -> Message + 'static) -> Self {
        Self {
            repository_url: None,
            email: None,
            password: None,
            on_login: Box::new(on_login)
        }
    }
}

impl<Message> Component<Message> for Login<Message> {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<Message> {
        match event {
            Event::RepositoryUrlChanged(repository_url) => {
                self.repository_url = Some(repository_url);
                None
            },
            Event::EmailChanged(email) => {
                self.email = Some(email);
                None
            },
            Event::PasswordChanged(password) => {
                self.password = Some(password);
                None
            }
            Event::LoginButtonPressed(repo_url, email, password) => {
                Some((self.on_login)(repo_url, email, password))
            },
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let repository_url = match &self.repository_url {
            Some(repository_url) => &repository_url.to_string(),
            None => "",
        };

        let repository_url_text: Element<_>  = text_input("Repository URL", repository_url)
            .on_input(Event::RepositoryUrlChanged)
            .width(Length::Fill)
            .into();

        let email_text: Element<_> = text_input("email", self.email.as_deref().unwrap_or(""))
            .on_input(Event::EmailChanged)
            .width(Length::Fill)
            .into();

        let password_text: Element<_> = text_input("password", self.password.as_deref().unwrap_or(""))
            .on_input(Event::PasswordChanged)
            .width(Length::Fill)
            .into();

        let mut login_button: Button<_, Theme, Renderer> = button(
            text("Login")
                .vertical_alignment(Vertical::Center),
        ).into();

        if let (Some(repository_url), Some(email), Some(password)) = (&self.repository_url, &self.email, &self.password) {
            if let Ok(repository_url) = Url::parse(&repository_url) {
                login_button = login_button.on_press(Event::LoginButtonPressed(repository_url.clone(), email.clone(), password.clone()));
            }
        }

        column![
            repository_url_text,
            email_text,
            password_text,
            login_button,
        ].into()
    }
}

impl<'a, Message> From<Login<Message>> for Element<'a, Message>
    where Message: 'a
{
    fn from(component: Login<Message>) -> Self {
        iced::widget::component(component)
    }
}
