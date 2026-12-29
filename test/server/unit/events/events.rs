//! How events reach whoever's listening: everyone listening gets each one, no one listening is no trouble, and a
//! listener that falls too far behind is told what it missed and carries on.

use common::db::commit::CommitId;
use tokio::sync::broadcast::error::{RecvError, TryRecvError};

use super::*;
use crate::events::{details::commitmessageedited::CommitMessageEdited, eventbranch::EventBranch, eventdetails::EventDetails};

/// An event told apart from others by its revision.
fn event(revision: u64) -> Event {
    let details = EventDetails::CommitMessageEdited(CommitMessageEdited {
        commit_id: CommitId::new(0),
        branch: EventBranch { id: Default::default(), name: "main".to_owned(), full_name: "main".to_owned() },
        old_message: "old".to_owned(),
        new_message: "new".to_owned(),
    });
    Event::new(Some(revision), None, details)
}

#[tokio::test]
async fn everyone_listening_gets_each_event_in_order() -> Result<(), anyhow::Error> {
    let events = Events::new();
    let mut first = events.subscribe();
    let mut second = events.clone().subscribe();

    events.publish(event(1));
    events.clone().publish(event(2));

    for listener in [&mut first, &mut second] {
        assert_eq!(listener.recv().await?.revision, Some(1));
        assert_eq!(listener.recv().await?.revision, Some(2));
        assert_eq!(listener.try_recv().unwrap_err(), TryRecvError::Empty);
    }
    Ok(())
}

#[tokio::test]
async fn an_event_published_with_no_one_listening_is_gone() -> Result<(), anyhow::Error> {
    let events = Events::new();

    events.publish(event(1));
    let mut listener = events.subscribe();
    assert_eq!(listener.try_recv().unwrap_err(), TryRecvError::Empty);

    // Nor does it stop later ones, before or after the last listener has gone.
    events.publish(event(2));
    assert_eq!(listener.recv().await?.revision, Some(2));
    drop(listener);
    events.publish(event(3));
    assert_eq!(events.subscribe().try_recv().unwrap_err(), TryRecvError::Empty);
    Ok(())
}

#[tokio::test]
async fn a_listener_that_falls_behind_is_told_what_it_missed_and_carries_on() -> Result<(), anyhow::Error> {
    const MISSED: u64 = 3;
    let events = Events::new();
    let mut behind = events.subscribe();
    let mut keeping_up = events.subscribe();

    let last = u64::try_from(CAPACITY)? + MISSED;
    for revision in 1..=last {
        events.publish(event(revision));
        assert_eq!(keeping_up.recv().await?.revision, Some(revision));
    }

    assert_eq!(behind.recv().await.unwrap_err(), RecvError::Lagged(MISSED));
    for revision in MISSED + 1..=last {
        assert_eq!(behind.recv().await?.revision, Some(revision));
    }

    events.publish(event(last + 1));
    assert_eq!(behind.recv().await?.revision, Some(last + 1));
    Ok(())
}
