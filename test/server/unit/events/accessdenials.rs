//! That a refusal is published at once, and its repeats together, so a client that keeps trying can't push out other events.

use std::sync::Arc;

use common::auth::permission::PermissionType;
use tokio::{sync::broadcast::Receiver, time::advance};

use super::*;
use crate::events::{details::accessdenied::AccessDenied, event::Event, eventdetails::EventDetails, operation::Operation};

const USER: &str = "01900000-0000-7000-8000-000000000001";
const OTHER_USER: &str = "01900000-0000-7000-8000-000000000002";

fn denial(user_id: &str, operation: Operation, permission_type: PermissionType) -> AccessDenial {
    AccessDenial { user_id: user_id.parse().unwrap(), operation, permission_types: vec![permission_type] }
}

fn create_branch() -> AccessDenial {
    denial(USER, Operation::CreateBranch, PermissionType::BranchCreate)
}

/// Lets the tasks publishing repeats run, now and once `duration` has passed.
async fn wait(duration: Duration) {
    settle().await;
    advance(duration).await;
    settle().await;
}

async fn settle() {
    for _ in 0..10 {
        tokio::task::yield_now().await;
    }
}

/// The refusals published since this was last called, each with its count.
fn published(listener: &mut Receiver<Arc<Event>>) -> Vec<(AccessDenial, u64)> {
    std::iter::from_fn(|| listener.try_recv().ok()).map(|event| {
        let EventDetails::AccessDenied(AccessDenied { operation, permission_types, count }) = event.details.clone() else { panic!("Got {event:?}") };
        assert_eq!(event.revision, None);
        (AccessDenial { user_id: event.user_id.unwrap(), operation, permission_types }, count)
    }).collect()
}

#[tokio::test(start_paused = true)]
async fn repeats_are_published_together() {
    let events = Events::new();
    let mut listener = events.subscribe();
    let denials = AccessDenials::new(&events);

    denials.publish(create_branch());
    assert_eq!(published(&mut listener), [(create_branch(), 1)]);

    for _ in 0..2000 {
        denials.clone().publish(create_branch());
    }
    wait(REPEAT_WINDOW - Duration::from_secs(1)).await;
    assert_eq!(published(&mut listener), []);
    wait(Duration::from_secs(1)).await;
    assert_eq!(published(&mut listener), [(create_branch(), 2000)]);

    // Those after it are counted afresh
    denials.publish(create_branch());
    assert_eq!(published(&mut listener), []);
    wait(REPEAT_WINDOW).await;
    assert_eq!(published(&mut listener), [(create_branch(), 1)]);
}

#[tokio::test(start_paused = true)]
async fn a_refusal_with_no_repeats_is_forgotten() {
    let events = Events::new();
    let mut listener = events.subscribe();
    let denials = AccessDenials::new(&events);

    denials.publish(create_branch());
    wait(REPEAT_WINDOW).await;
    assert_eq!(published(&mut listener), [(create_branch(), 1)]);
    assert!(denials.repeats().is_empty());

    // So the next is published at once, as the first was
    denials.publish(create_branch());
    assert_eq!(published(&mut listener), [(create_branch(), 1)]);
}

#[tokio::test(start_paused = true)]
async fn only_the_same_refusal_is_a_repeat() {
    let events = Events::new();
    let mut listener = events.subscribe();
    let denials = AccessDenials::new(&events);

    let different = [
        create_branch(),
        denial(OTHER_USER, Operation::CreateBranch, PermissionType::BranchCreate),
        denial(USER, Operation::RenameBranch, PermissionType::BranchEdit),
        denial(USER, Operation::RenameBranch, PermissionType::BranchEditOwn),
    ];
    for denial in &different {
        denials.publish(denial.clone());
    }
    assert_eq!(published(&mut listener), different.clone().map(|denial| (denial, 1)));

    denials.publish(create_branch());
    wait(REPEAT_WINDOW).await;
    assert_eq!(published(&mut listener), [(create_branch(), 1)]);
}
