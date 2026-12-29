//! Sending one event to one webhook: what's sent, which answers and failures are tried again, and which addresses are
//! refused.

use backon::BackoffBuilder;
use common::{auth::{eventtype::EventType, validation::webhookurl::WebhookUrl, webhook::WebhookId}, db::{commit::CommitId, user::UserId}};
use jiff::Timestamp;
use reqwest::StatusCode;
use tokio::net::TcpListener;
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::{any, path}};

use super::*;
use crate::events::{details::commitdeleted::CommitDeleted, eventbranch::EventBranch, eventdetails::EventDetails, testdetails::TestDetails};

const TOKEN: &str = "s3cret";

fn webhook(url: &str) -> Webhook {
    Webhook {
        id: WebhookId::new(&Timestamp::now()),
        name: "Build".to_owned(),
        url: WebhookUrl::try_new(url).unwrap(),
        event_types: vec![EventType::CommitDeleted],
        branch_patterns: Vec::new(),
        enabled: true,
    }
}

fn event() -> Event {
    Event::new(Some(42), Some(UserId::default()), EventDetails::CommitDeleted(CommitDeleted {
        commit_id: CommitId::new(7),
        branch: EventBranch { id: Default::default(), name: "main".to_owned(), full_name: "main".to_owned() },
        message: "Say \"hello\"\n\nwörld".to_owned(),
        author_id: Default::default(),
    }))
}

/// A sender as the server's, but without the long waits between tries.
fn sender(private_addresses: bool) -> WebhookSender {
    common::install_crypto_provider();
    let sender = WebhookSender::new(private_addresses).unwrap();
    WebhookSender { retries: sender.retries.with_min_delay(Duration::from_millis(1)), ..sender }
}

/// An endpoint that always answers with `response`.
async fn endpoint(response: ResponseTemplate) -> MockServer {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(response).mount(&server).await;
    server
}

async fn tries(server: &MockServer) -> usize {
    server.received_requests().await.unwrap().len()
}

#[tokio::test]
async fn the_events_json_is_posted_to_the_webhooks_url() -> Result<(), anyhow::Error> {
    let server = endpoint(ResponseTemplate::new(200)).await;
    let event = event();

    sender(true).send(&webhook(&format!("{}/hook?token={TOKEN}", server.uri())), &event).await?;

    let requests = server.received_requests().await.unwrap();
    let [request] = requests.as_slice() else { panic!("Expected one request, got {requests:?}") };
    assert_eq!(request.method.as_str(), "POST");
    assert_eq!(request.url.path(), "/hook");
    assert_eq!(request.url.query(), Some("token=s3cret"));
    assert_eq!(request.headers["content-type"], "application/json");
    assert_eq!(request.body_json::<serde_json::Value>()?, serde_json::to_value(&event)?);
    Ok(())
}

#[tokio::test]
async fn any_2xx_is_success() -> Result<(), anyhow::Error> {
    for status in [201, 202, 204] {
        let server = endpoint(ResponseTemplate::new(status)).await;
        sender(true).send(&webhook(&server.uri()), &event()).await?;
        assert_eq!(tries(&server).await, 1, "{status}");
    }
    Ok(())
}

#[tokio::test]
async fn answers_that_could_be_temporary_are_tried_three_times() {
    for status in [408, 429, 500, 502, 503, 504] {
        let server = endpoint(ResponseTemplate::new(status)).await;
        let err = sender(true).send(&webhook(&server.uri()), &event()).await.unwrap_err();
        assert!(matches!(err, SendError::Status(answered) if answered == status), "{status} gave {err}");
        assert_eq!(tries(&server).await, 3, "{status}");
    }
}

#[test]
fn tries_are_spread_over_half_a_minute() {
    assert_eq!(RETRIES.build().collect::<Vec<_>>(), [Duration::from_secs(5), Duration::from_secs(25)]);
}

#[tokio::test]
async fn other_answers_are_not_tried_again() {
    for status in [400, 401, 403, 404, 410] {
        let server = endpoint(ResponseTemplate::new(status)).await;
        let err = sender(true).send(&webhook(&server.uri()), &event()).await.unwrap_err();
        assert!(matches!(err, SendError::Status(answered) if answered == status), "{status} gave {err}");
        assert_eq!(tries(&server).await, 1, "{status}");
    }
}

#[tokio::test]
async fn an_endpoint_that_recovers_gets_the_same_event() -> Result<(), anyhow::Error> {
    let server = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(503)).up_to_n_times(1).with_priority(1).mount(&server).await;
    Mock::given(any()).respond_with(ResponseTemplate::new(200)).mount(&server).await;

    sender(true).send(&webhook(&server.uri()), &event()).await?;

    let requests = server.received_requests().await.unwrap();
    assert_eq!(requests.len(), 2);
    assert_eq!(requests[0].body, requests[1].body, "with the same ID, so the endpoint can tell it's the same event");
    Ok(())
}

#[tokio::test]
async fn redirects_are_not_followed() {
    let server = MockServer::start().await;
    Mock::given(path("/hook")).respond_with(ResponseTemplate::new(307).insert_header("location", "/other")).mount(&server).await;
    Mock::given(path("/other")).respond_with(ResponseTemplate::new(200)).mount(&server).await;

    let err = sender(true).send(&webhook(&format!("{}/hook", server.uri())), &event()).await.unwrap_err();
    assert!(matches!(err, SendError::Status(StatusCode::TEMPORARY_REDIRECT)), "{err}");
    assert_eq!(tries(&server).await, 1);
}

#[tokio::test]
async fn an_endpoint_that_does_not_answer_in_time_is_tried_again() {
    let server = endpoint(ResponseTemplate::new(200).set_delay(Duration::from_secs(60))).await;
    let sender = WebhookSender { timeout: Duration::from_millis(200), ..sender(true) };

    let err = sender.send(&webhook(&server.uri()), &event()).await.unwrap_err();
    assert!(matches!(&err, SendError::Request(_)) && err.to_string().contains("timed out"), "{err}");
    assert_eq!(tries(&server).await, 3);
}

/// Errors are logged, and a webhook's URL can hold a token.
#[tokio::test]
async fn a_dropped_connection_is_tried_again_and_its_error_has_no_url() -> Result<(), anyhow::Error> {
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let url = format!("http://{}/{TOKEN}?token={TOKEN}", listener.local_addr()?);
    let dropping = tokio::spawn(async move {
        for _ in 0..3 {
            drop(listener.accept().await.unwrap());
        }
    });

    let err = sender(true).send(&webhook(&url), &event()).await.unwrap_err();
    assert!(matches!(err, SendError::Request(_)), "{err}");
    for text in [err.to_string(), format!("{err:?}")] {
        assert!(!text.contains(TOKEN), "{text}");
    }
    // It only ends after a third connection
    tokio::time::timeout(Duration::from_secs(10), dropping).await??;
    Ok(())
}

#[tokio::test]
async fn private_addresses_are_refused_unless_enabled() -> Result<(), anyhow::Error> {
    let server = endpoint(ResponseTemplate::new(200)).await;
    let port = server.address().port();
    for host in ["127.0.0.1", "localhost"] {
        let webhook = webhook(&format!("http://{host}:{port}/"));
        let err = sender(false).send(&webhook, &event()).await.unwrap_err();
        assert!(matches!(err, SendError::PrivateAddress), "{host} gave {err}");
    }
    assert_eq!(tries(&server).await, 0);

    sender(true).send(&webhook(&format!("http://127.0.0.1:{port}/")), &event()).await?;
    assert_eq!(tries(&server).await, 1);
    Ok(())
}

/// Someone's waiting for the answer.
#[tokio::test]
async fn sending_once_gives_the_answer_and_never_tries_again() -> Result<(), anyhow::Error> {
    let test = Event::new(None, Some(UserId::default()), TestDetails::Test {});
    let accepting = endpoint(ResponseTemplate::new(202)).await;
    assert_eq!(sender(true).send_once(&webhook(&accepting.uri()), &test).await?, StatusCode::ACCEPTED);
    let requests = accepting.received_requests().await.unwrap();
    assert_eq!(requests[0].body_json::<serde_json::Value>()?, serde_json::to_value(&test)?);

    let failing = endpoint(ResponseTemplate::new(503)).await;
    let err = sender(true).send_once(&webhook(&failing.uri()), &test).await.unwrap_err();
    assert!(matches!(err, SendError::Status(StatusCode::SERVICE_UNAVAILABLE)), "{err}");
    assert_eq!(tries(&failing).await, 1);

    let err = sender(false).send_once(&webhook(&failing.uri()), &test).await.unwrap_err();
    assert!(matches!(err, SendError::PrivateAddress), "{err}");
    assert_eq!(tries(&failing).await, 1);
    Ok(())
}

/// `localhost` stands in for a domain name whose DNS records hold a private address, which only the lookup shows.
#[tokio::test]
async fn a_name_that_leads_to_a_private_address_is_refused_once_looked_up() {
    let server = endpoint(ResponseTemplate::new(200)).await;
    let url = Url::parse(&format!("http://localhost:{}/", server.address().port())).unwrap();

    let err = sender(false).post(&url, &event()).await.unwrap_err();
    assert!(matches!(err, SendError::PrivateAddress), "{err}");
    assert!(!err.is_temporary());
    assert_eq!(tries(&server).await, 0);
}
