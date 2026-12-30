//! Which webhooks are given an event, and that a slow or full one holds up no other.

use std::{path::Path, time::Duration};

use common::{auth::{eventtype::EventType, validation::webhookurl::WebhookUrl}, db::commit::CommitId};
use jiff::Timestamp;
use tokio::{sync::mpsc::error::TryRecvError, time::{sleep, timeout}};
use url::Url;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

use super::*;
use crate::{auth::Auth, events::{details::commitmessageedited::CommitMessageEdited, eventbranch::EventBranch, eventdetails::EventDetails}, serverconfig::logintype::LoginType};

async fn dispatcher(server_dir: &Path) -> Result<WebhookDispatcher, anyhow::Error> {
    common::install_crypto_provider();
    let auth = Auth::new(server_dir, &LoginType::SelfManaged, &None, &Url::parse("http://127.0.0.1")?, true, &Events::new()).await?;
    Ok(WebhookDispatcher::new(auth, Arc::new(WebhookSender::new(true)?)))
}

/// Saves a webhook for `event_types` on every branch.
async fn add(auth: &Auth, name: &str, url: &str, event_types: &[EventType]) -> Result<Webhook, anyhow::Error> {
    let Auth::SelfManaged(auth) = auth;
    Ok(toasty::create!(Webhook {
        id: WebhookId::new(&Timestamp::now()),
        name: name,
        url: WebhookUrl::try_new(url)?,
        event_types: event_types.to_vec(),
        branch_patterns: Vec::<String>::new(),
        enabled: true,
    }).exec(&mut auth.auth_db.clone()).await?)
}

async fn set_enabled(auth: &Auth, webhook: &mut Webhook, enabled: bool) -> Result<(), anyhow::Error> {
    let Auth::SelfManaged(auth) = auth;
    toasty::update!(webhook { enabled: enabled }).exec(&mut auth.auth_db.clone()).await?;
    Ok(())
}

async fn delete(auth: &Auth, webhook: &Webhook) -> Result<(), anyhow::Error> {
    let Auth::SelfManaged(auth) = auth;
    Webhook::filter_by_id(webhook.id).delete().exec(&mut auth.auth_db.clone()).await?;
    Ok(())
}

/// Puts a queue for `webhook` in the dispatcher that nothing sends from, and gives what's put in it.
fn hold(dispatcher: &mut WebhookDispatcher, webhook: &Webhook, capacity: usize) -> mpsc::Receiver<Arc<Event>> {
    let (queue, waiting) = mpsc::channel(capacity);
    dispatcher.queues.insert(webhook.id, queue);
    waiting
}

/// An event told apart from others by its revision.
fn event(revision: u64) -> Arc<Event> {
    let details = EventDetails::CommitMessageEdited(CommitMessageEdited {
        commit_id: CommitId::new(0),
        branch: EventBranch { id: Default::default(), name: "main".to_owned(), full_name: "main".to_owned() },
        old_message: "old".to_owned(),
        new_message: "new".to_owned(),
    });
    Arc::new(Event::new(Some(revision), None, details))
}

fn waiting_revisions(waiting: &mut mpsc::Receiver<Arc<Event>>) -> Vec<Option<u64>> {
    std::iter::from_fn(|| waiting.try_recv().ok()).map(|event| event.revision).collect()
}

/// The revisions of the events `server` was sent, once there are `count` of them.
async fn received(server: &MockServer, count: usize) -> Result<Vec<u64>, anyhow::Error> {
    timeout(Duration::from_secs(8), async {
        while server.received_requests().await.unwrap().len() < count {
            sleep(Duration::from_millis(10)).await;
        }
    }).await?;
    Ok(server.received_requests().await.unwrap().iter()
        .map(|request| request.body_json::<serde_json::Value>().unwrap()["revision"].as_u64().unwrap())
        .collect())
}

async fn endpoint(response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(response).mount(&server).await;
    server
}

#[tokio::test]
async fn only_enabled_webhooks_that_chose_the_event_are_given_it() -> Result<(), anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let mut dispatcher = dispatcher(dir.path()).await?;
    let auth = dispatcher.auth.clone();
    let chose = add(&auth, "Chose it", "http://127.0.0.1/", &[EventType::CommitMessageEdited]).await?;
    let other = add(&auth, "Chose another", "http://127.0.0.1/", &[EventType::CommitCreated]).await?;
    let mut disabled = add(&auth, "Disabled", "http://127.0.0.1/", &[EventType::CommitMessageEdited]).await?;
    set_enabled(&auth, &mut disabled, false).await?;
    let mut chose = hold(&mut dispatcher, &chose, 5);
    let mut other = hold(&mut dispatcher, &other, 5);
    let mut waiting_disabled = hold(&mut dispatcher, &disabled, 5);

    dispatcher.dispatch(&event(1)).await;
    assert_eq!(waiting_revisions(&mut chose), [Some(1)]);
    assert_eq!(waiting_revisions(&mut other), []);
    assert_eq!(waiting_revisions(&mut waiting_disabled), []);

    // Changes to webhooks count from the next event
    set_enabled(&auth, &mut disabled, true).await?;
    dispatcher.dispatch(&event(2)).await;
    assert_eq!(waiting_revisions(&mut waiting_disabled), [Some(2)]);
    Ok(())
}

#[tokio::test]
async fn a_full_queue_drops_events_for_that_webhook_only() -> Result<(), anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let mut dispatcher = dispatcher(dir.path()).await?;
    let auth = dispatcher.auth.clone();
    let full = add(&auth, "Full", "http://127.0.0.1/", &[EventType::CommitMessageEdited]).await?;
    let roomy = add(&auth, "Roomy", "http://127.0.0.1/", &[EventType::CommitMessageEdited]).await?;
    let mut full = hold(&mut dispatcher, &full, 2);
    let mut roomy = hold(&mut dispatcher, &roomy, 5);

    for revision in 1..=3 {
        dispatcher.dispatch(&event(revision)).await;
    }
    assert_eq!(waiting_revisions(&mut full), [Some(1), Some(2)]);

    // It gets events again once there's room
    dispatcher.dispatch(&event(4)).await;
    assert_eq!(waiting_revisions(&mut full), [Some(4)]);
    assert_eq!(waiting_revisions(&mut roomy), [Some(1), Some(2), Some(3), Some(4)]);
    Ok(())
}

#[tokio::test]
async fn a_deleted_webhooks_queue_is_dropped() -> Result<(), anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let mut dispatcher = dispatcher(dir.path()).await?;
    let auth = dispatcher.auth.clone();
    let webhook = add(&auth, "Deleted", "http://127.0.0.1/", &[EventType::CommitMessageEdited]).await?;
    let mut waiting = hold(&mut dispatcher, &webhook, 5);

    delete(&auth, &webhook).await?;
    dispatcher.dispatch(&event(1)).await;
    assert_eq!(waiting.try_recv().unwrap_err(), TryRecvError::Disconnected);
    Ok(())
}

#[tokio::test]
async fn a_slow_endpoint_gets_one_event_at_a_time_and_delays_no_other_webhook() -> Result<(), anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let mut dispatcher = dispatcher(dir.path()).await?;
    let slow = endpoint(ResponseTemplate::new(200).set_delay(Duration::from_secs(60))).await;
    let fast = endpoint(ResponseTemplate::new(200)).await;
    add(&dispatcher.auth, "Slow", &slow.uri(), &[EventType::CommitMessageEdited]).await?;
    add(&dispatcher.auth, "Fast", &fast.uri(), &[EventType::CommitMessageEdited]).await?;

    dispatcher.dispatch(&event(1)).await;
    assert_eq!(received(&slow, 1).await?, [1]);
    dispatcher.dispatch(&event(2)).await;
    dispatcher.dispatch(&event(3)).await;
    assert_eq!(received(&fast, 3).await?, [1, 2, 3]);
    assert_eq!(received(&slow, 1).await?, [1], "the others wait for its answer");
    Ok(())
}

#[tokio::test]
async fn waiting_events_are_not_sent_once_a_webhook_is_disabled_or_deleted() -> Result<(), anyhow::Error> {
    let dir = tempfile::tempdir()?;
    let dispatcher = dispatcher(dir.path()).await?;
    let auth = dispatcher.auth.clone();
    let server = endpoint(ResponseTemplate::new(200)).await;
    let mut webhook = add(&auth, "Build", &server.uri(), &[EventType::CommitMessageEdited]).await?;
    let id = webhook.id;
    let send = async |revision| {
        let (queue, waiting) = mpsc::channel(1);
        queue.send(event(revision)).await.unwrap();
        drop(queue);
        send_waiting(auth.clone(), dispatcher.sender.clone(), id, waiting).await;
    };

    send(1).await;
    set_enabled(&auth, &mut webhook, false).await?;
    send(2).await;
    set_enabled(&auth, &mut webhook, true).await?;
    send(3).await;
    delete(&auth, &webhook).await?;
    send(4).await;
    assert_eq!(received(&server, 2).await?, [1, 3]);
    Ok(())
}
