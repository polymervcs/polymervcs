//! Listening to the server's events, as a logging tool would that connects to the server rather than having it call a
//! webhook: each one as it happens, for as long as they're allowed to.

use std::time::Duration;

use common::{auth::{permission::PermissionType, role::{Role, RoleId}}, client::sessionstore::load_session};
use reqwest::{Method, Response, StatusCode, header::{ACCEPT_ENCODING, CONTENT_ENCODING, CONTENT_TYPE}};
use serde_json::{Value, json};
use tokio::time::timeout;

use super::{accessdenied::assert_denied, events::listening, harness::TestServer, servicetokens::jenkins};
use crate::events::{details::userjoined::UserJoined, event::Event, eventdetails::EventDetails, operation::Operation};

const WAIT: Duration = Duration::from_secs(10);

struct Reader {
    response: Response,
    received: String,
}

impl Reader {
    /// Connects as most clients do, taking a compressed answer.
    async fn connect(server: &TestServer, token: &str) -> Result<Self, anyhow::Error> {
        let url = server.url.extend(["api", "v1", "events"])?.extended_server_url;
        let request = reqwest::Client::new().get(url).bearer_auth(token).header(ACCEPT_ENCODING, "zstd");
        let response = timeout(WAIT, request.send()).await??;
        assert_eq!(response.status(), StatusCode::OK);
        assert_eq!(response.headers()[CONTENT_TYPE], "text/event-stream");
        assert_eq!(response.headers().get(CONTENT_ENCODING), None, "Compressing it could hold events back");
        Ok(Self { response, received: String::new() })
    }

    /// The next event, or `None` if the server ended the stream.
    async fn next(&mut self) -> Result<Option<Value>, anyhow::Error> {
        loop {
            if let Some((message, rest)) = self.received.split_once("\n\n") {
                let event = message.strip_prefix("data: ").map(serde_json::from_str).transpose()?;
                self.received = rest.to_owned();
                // Otherwise it's a comment that keeps the connection open
                if event.is_some() {
                    return Ok(event);
                }
                continue;
            }
            match timeout(WAIT, self.response.chunk()).await?? {
                Some(chunk) => self.received.push_str(std::str::from_utf8(&chunk)?),
                None => return Ok(None),
            }
        }
    }
}

#[tokio::test]
async fn a_reader_gets_each_event_from_when_it_connects() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let role_id = server.add_role("Logger", &[PermissionType::EventStream]).await?;
    let (_, token) = jenkins(&server, role_id).await?;
    let mut reader = Reader::connect(&server, token.expose_secret()).await?;
    let mut other = Reader::connect(&server, token.expose_secret()).await?;

    for name in ["Artist", "Writer"] {
        let (made, events) = listening(&server, server.call::<Role>(&server.url, Method::PUT, &["roles", ""], &format!("name={name}"), None)).await;
        made?;
        let [event] = &events[..] else { panic!("Expected one event, got {events:?}") };
        let sent = serde_json::to_value(&**event)?;
        assert_eq!(sent["data"]["role"]["name"], name);
        assert_eq!(reader.next().await?, Some(sent.clone()));
        assert_eq!(other.next().await?, Some(sent));
    }
    Ok(())
}

/// Neither hears of what ended it, as that's published once it's done.
#[tokio::test]
async fn a_stream_ends_once_its_reader_may_not_listen() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let role_id = server.add_role("Logger", &[PermissionType::EventStream]).await?;
    let (_, revoked) = jenkins(&server, role_id).await?;
    let mut reader = Reader::connect(&server, revoked.expose_secret()).await?;
    server.call::<Value>(&server.url, Method::DELETE, &["servicetokens", &revoked.service_token.id.to_string()], "", None).await?;
    assert_eq!(reader.next().await?, None);

    let logger = server.add_user("logger@example.com", role_id).await?;
    let session = load_session(&logger.url).await?.expect("the logger is signed in");
    let mut reader = Reader::connect(&server, &session.access_token).await?;
    let (ended, events) = listening(&server, async {
        let query = format!("role_id={role_id}&permission_types[0]=CommitList");
        server.call::<Value>(&server.url, Method::PATCH, &["roles", ""], &query, None).await?;
        reader.next().await
    }).await;
    assert_eq!(ended?, None);
    assert_denied(&events[1..], logger.user_id, Operation::StreamEvents, &[PermissionType::EventStream]);
    Ok(())
}

#[tokio::test]
async fn a_reader_that_falls_behind_misses_the_oldest_events_and_carries_on() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let (_, token) = jenkins(&server, RoleId::ADMIN).await?;
    let mut reader = Reader::connect(&server, token.expose_secret()).await?;

    // With nothing awaited, the server can't send any until they're all published. The last is one more than are kept
    let published = (0..=1024).map(|revision| Event::new(Some(revision), None, EventDetails::UserJoined(UserJoined { target_user_id: token.service_token.service_user_id })));
    for event in published {
        server.events.publish(event);
    }

    for revision in 1..=1024 {
        assert_eq!(reader.next().await?.expect("the stream ended")["revision"], json!(revision));
    }
    Ok(())
}
