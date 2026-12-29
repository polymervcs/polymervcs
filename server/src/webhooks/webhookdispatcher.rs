use std::{collections::HashMap, sync::Arc};

use common::auth::webhook::{Webhook, WebhookId};
use dioxus::prelude::*;
use tokio::sync::{broadcast::{self, error::RecvError}, mpsc};

use crate::{events::{event::Event, events::Events}, serverstate::ServerAuth, webhooks::{webhookfilter::WebhookFilter, webhooksender::WebhookSender}};

/// How many events can wait for one webhook.
const QUEUE_CAPACITY: usize = 256;

/// Gives each event to the webhooks it's for. Every webhook has a queue and a task of its own, so a slow one holds up
/// neither the others nor the dispatcher.
struct WebhookDispatcher {
    auth: ServerAuth,
    sender: Arc<WebhookSender>,
    queues: HashMap<WebhookId, mpsc::Sender<Arc<Event>>>,
}

/// Starts sending what's published to `events` from now on to the webhooks it's for.
pub(crate) fn spawn_webhook_dispatcher(auth: ServerAuth, events: &Events, sender: WebhookSender) {
    let listener = events.subscribe();
    tokio::spawn(WebhookDispatcher::new(auth, sender).run(listener));
}

impl WebhookDispatcher {
    fn new(auth: ServerAuth, sender: WebhookSender) -> Self {
        Self { auth, sender: Arc::new(sender), queues: HashMap::new() }
    }

    async fn run(mut self, mut listener: broadcast::Receiver<Arc<Event>>) {
        loop {
            match listener.recv().await {
                Ok(event) => self.dispatch(&event).await,
                Err(RecvError::Lagged(missed)) => warn!("Events came faster than they could be given to webhooks, so {missed} weren't sent to any"),
                Err(RecvError::Closed) => return,
            }
        }
    }

    async fn dispatch(&mut self, event: &Arc<Event>) {
        let webhooks = match self.auth.webhooks().await {
            Ok(webhooks) => webhooks,
            Err(err) => {
                warn!("The {} event {} wasn't sent to any webhook, as they couldn't be read: {err:#}", event.details.event_type(), event.id);
                return;
            },
        };
        // The tasks of deleted webhooks end once their queues are gone
        self.queues.retain(|id, _| webhooks.iter().any(|webhook| webhook.id == *id));
        for webhook in webhooks.iter().filter(|webhook| webhook.enabled) {
            match WebhookFilter::new(webhook) {
                Ok(filter) if filter.matches(&event.details) => self.enqueue(webhook, event),
                Ok(_) => {},
                Err(err) => warn!("The {} event {} wasn't sent to the {} webhook, as one of its branch patterns isn't valid: {err}", event.details.event_type(), event.id, webhook.name),
            }
        }
    }

    fn enqueue(&mut self, webhook: &Webhook, event: &Arc<Event>) {
        let queue = self.queues.entry(webhook.id).or_insert_with(|| {
            let (queue, waiting) = mpsc::channel(QUEUE_CAPACITY);
            tokio::spawn(send_waiting(self.auth.clone(), self.sender.clone(), webhook.id, waiting));
            queue
        });
        if let Err(err) = queue.try_send(event.clone()) {
            warn!("The {} event {} wasn't sent to the {} webhook, as its queue can't take it: {err}", event.details.event_type(), event.id, webhook.name);
        }
    }
}

// Sends one event at a time to the webhook `webhook_id`, until its queue is gone and there's nothing left in it.
async fn send_waiting(auth: ServerAuth, sender: Arc<WebhookSender>, webhook_id: WebhookId, mut waiting: mpsc::Receiver<Arc<Event>>) {
    while let Some(event) = waiting.recv().await {
        // Read again, as the webhook can be changed, disabled or deleted while an event waits
        let webhook = match auth.webhook(webhook_id).await {
            Ok(Some(webhook)) if webhook.enabled => webhook,
            Ok(_) => continue,
            Err(err) => {
                warn!("The {} event {} wasn't sent to a webhook, as it couldn't be read: {err:#}", event.details.event_type(), event.id);
                continue;
            },
        };
        if let Err(err) = sender.send(&webhook, &event).await {
            warn!("Failed to send the {} event {} to the {} webhook: {err}", event.details.event_type(), event.id, webhook.name);
        }
    }
}

#[cfg(test)]
#[path = "../../../test/server/unit/webhooks/webhookdispatcher.rs"]
mod tests;
