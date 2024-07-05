use iced::{alignment::{Horizontal, Vertical}, widget::{button, column, container, text, Component}, Element, Length};
use iced_aw::{modal, TabLabel, Tabs};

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
}

#[derive(Clone)]
pub enum Event {
    OpenTab(TabId),
    CloseTab(TabId),
    SetModal(Modal),
    CloseWorkspace,
}

pub struct Workspace<Message> { 
    active_tab: TabId,
    modal: Modal,
 
    on_close_workspace: Box<dyn Fn() -> Message>,
}

impl<Message> Workspace<Message> {
    pub fn new(
        on_close_workspace: impl Fn() -> Message + 'static,
    ) -> Self {
        Self { 
            active_tab: TabId::Home,
            modal: Modal::None,

            on_close_workspace: Box::new(on_close_workspace),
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
            Event::CloseWorkspace => {
                Some((self.on_close_workspace)())
            }
        }
    }

    fn view(&self, _state: &Self::State) -> Element<Self::Event> {
        let home_container: Element<_> = column![
            button(
                text("Close Workspace")
                .horizontal_alignment(Horizontal::Center)
            )
            .on_press(Event::CloseWorkspace),
        ]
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
