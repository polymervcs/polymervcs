use std::path::PathBuf;

use iced::{alignment::{Horizontal, Vertical}, widget::{button, container, text, Component}, Element, Length};
use iced_aw::{modal, TabLabel, Tabs};
use url::Url;

use crate::widgets::createworkspace::CreateWorkspace;

#[derive(Clone, PartialEq, Eq, Debug)]
pub enum TabId {
    Home,
    Repository,
    Branch,
    Settings,
}

#[derive(Debug, Clone)]
pub enum Modal {
    None,
    CreateNewWorkspace
}

#[derive(Clone)]
pub enum Event {
    OpenTab(TabId),
    CloseTab(TabId),
    SetModal(Modal),
    CreateNewWorkspace(String, PathBuf, Url),
}

pub struct Workspace<Message> { 
    active_tab: TabId,
    modal: Modal,
    path: PathBuf,
 
    on_create_workspace: Box<dyn Fn(String, PathBuf, Url) -> Message>,
}

impl<Message> Workspace<Message> {
    pub fn new(path: PathBuf, on_create_workspace: impl Fn(String, PathBuf, Url) -> Message + 'static) -> Self {
        Self { 
            active_tab: TabId::Home,
            modal: Modal::None,
            path,

            on_create_workspace: Box::new(on_create_workspace)
        }
    }
}

impl<Message> Component<Message> for Workspace<Message> {
    type State = ();
    type Event = Event;

    fn update(&mut self, _state: &mut Self::State, event: Self::Event) -> Option<Message> {
        match event {
            Event::OpenTab(tab_id) => {
                self.active_tab = tab_id;
                None
            },
            Event::CloseTab(_) => None,
            Event::SetModal(modal) => {
                self.modal = modal;
                None
            },
            Event::CreateNewWorkspace(name, path, url) => {
                (self.on_create_workspace)(name, path, url);
                None
            }
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let home_container: Element<_> = container(
            button(
                text("Create Workspace")
                .horizontal_alignment(Horizontal::Center)
            )
            .on_press(Event::SetModal(Modal::CreateNewWorkspace))
        )
        .center_y()
        .center_x()
        .width(Length::Fill)
        .height(Length::Fill)
        .into();      
        
        let underlay: Element<_> = Tabs::new(Event::OpenTab)
            .tab_icon_position(iced_aw::tabs::Position::Bottom)
            .tab_bar_position(iced_aw::TabBarPosition::Top)
            .on_close(Event::CloseTab)
            .push(TabId::Home, TabLabel::Text("Home".to_owned()), home_container)
            .push(TabId::Repository, TabLabel::Text("Repository".to_owned()), container(text("")))
            .push(TabId::Branch, TabLabel::Text("Branch".to_owned()), container(text("")))
            .push(TabId::Settings, TabLabel::Text("Settings".to_owned()), container(text("")))
            .width(Length::Fill)
            .height(Length::Fill)
            .set_active_tab(&self.active_tab)            
            .into();

        let overlay: Option<Element<Event>> = match &self.modal {
            Modal::None => None,
            Modal::CreateNewWorkspace => Some(CreateWorkspace::new(on_create_workspace).into()),           
        };

        modal(underlay, overlay)
            .backdrop(Event::SetModal(Modal::None))
            .on_esc(Event::SetModal(Modal::None))
            .align_y(Vertical::Center)
            .into()
    }
}

impl<'a, Message> From<Workspace<Message>> for Element<'a, Message>
    where Message: 'a
{
    fn from(item: Workspace<Message>) -> Self {
        iced::widget::component(item)
    }
}

fn on_create_workspace(name: String, path: PathBuf, url: url::Url) -> Event {
    Event::CreateNewWorkspace(name, path, url)
}