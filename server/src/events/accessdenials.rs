use std::{collections::{HashMap, hash_map::Entry}, mem, sync::{Arc, Mutex, MutexGuard, PoisonError}, time::Duration};

use tokio::time::sleep;

use crate::events::{accessdenial::AccessDenial, events::Events};

const REPEAT_WINDOW: Duration = Duration::from_secs(60);

#[derive(Debug, Clone)]
pub(crate) struct AccessDenials {
    events: Events,
    /// The repeats of each recent refusal that aren't published yet.
    repeats: Arc<Mutex<HashMap<AccessDenial, u64>>>,
}

impl AccessDenials {
    pub(crate) fn new(events: &Events) -> Self {
        Self { events: events.clone(), repeats: Arc::default() }
    }

    pub(crate) fn publish(&self, denial: AccessDenial) {
        match self.repeats().entry(denial.clone()) {
            Entry::Occupied(mut repeats) => {
                *repeats.get_mut() += 1;
                return;
            },
            Entry::Vacant(repeats) => { repeats.insert(0); },
        }
        self.events.publish(denial.event(1));
        tokio::spawn(self.clone().publish_repeats(denial));
    }

    async fn publish_repeats(self, denial: AccessDenial) {
        loop {
            sleep(REPEAT_WINDOW).await;
            match self.take_repeats(&denial) {
                0 => return,
                count => self.events.publish(denial.event(count)),
            }
        }
    }

    fn take_repeats(&self, denial: &AccessDenial) -> u64 {
        let mut repeats = self.repeats();
        let count = repeats.get_mut(denial).map(mem::take).unwrap_or_default();
        if count == 0 {
            repeats.remove(denial);
        }
        count
    }

    fn repeats(&self) -> MutexGuard<'_, HashMap<AccessDenial, u64>> {
        self.repeats.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/events/accessdenials.rs"]
mod tests;
