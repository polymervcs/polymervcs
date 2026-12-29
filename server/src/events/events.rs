use std::sync::Arc;

use tokio::sync::broadcast;

use crate::events::event::Event;
const CAPACITY: usize = 1024;

#[derive(Debug, Clone)]
pub(crate) struct Events(broadcast::Sender<Arc<Event>>);

impl Events {
    pub(crate) fn new() -> Self {
        Self(broadcast::Sender::new(CAPACITY))
    }

    pub(crate) fn publish(&self, event: Event) {
        #[expect(clippy::let_underscore_must_use, reason = "it only fails when no one's listening, when there's no one to tell")]
        let _ = self.0.send(Arc::new(event));
    }
    
    #[cfg_attr(not(test), expect(dead_code, reason = "nothing listens for events yet"))]
    pub(crate) fn subscribe(&self) -> broadcast::Receiver<Arc<Event>> {
        self.0.subscribe()
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/events/events.rs"]
mod tests;
