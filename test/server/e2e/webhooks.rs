//! Adding, changing and deleting webhooks through the server's routes: what it saves, what it refuses, and who may.
//! Also that a webhook is sent what happens on the server, and test events when someone asks.

use std::time::Duration;

use common::{auth::{eventtype::EventType, permission::PermissionType, webhook::Webhook, webhooktestresult::WebhookTestResult}, testing::Tree};
use reqwest::{Method, StatusCode};
use serde_json::{Value, json};
use tokio::time::{sleep, timeout};
use wiremock::{Mock, MockServer, ResponseTemplate, matchers::any};

use super::harness::{TestServer, commit_all, write_tree};

fn settings(name: &str, url: &str) -> Value {
    json!({ "name": name, "url": url, "event_types": ["CommitCreated"], "branch_patterns": [], "enabled": true })
}

/// `settings` with `field` changed to `value`.
fn with(mut settings: Value, field: &str, value: Value) -> Value {
    settings[field] = value;
    settings
}

async fn webhooks(server: &TestServer) -> Result<Vec<Webhook>, anyhow::Error> {
    server.call(&server.url, Method::GET, &["webhooks"], "", None).await
}

async fn add(server: &TestServer, settings: Value) -> Result<Webhook, anyhow::Error> {
    server.call(&server.url, Method::POST, &["webhooks"], "", Some(json!({ "settings": settings }))).await
}

/// Checks the server answers `method` with `status` and a message that has `message` in it.
async fn assert_refused(server: &TestServer, method: Method, path: &[&str], body: Option<Value>, status: StatusCode, message: &str) -> Result<(), anyhow::Error> {
    let (actual, text) = server.send_json(&server.url, method, path, body.clone()).await?;
    assert_eq!(actual, status, "{body:?} gave {text}");
    assert!(text.contains(message), "{body:?} gave {text}");
    Ok(())
}

#[tokio::test]
async fn webhooks_are_added_changed_and_deleted() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    assert_eq!(webhooks(&server).await?, []);

    let log = add(&server, json!({
        "name": " Log ",
        "url": " HTTPS://Log.example.com/hook?token=abc ",
        "event_types": ["BranchDeleted", "CommitCreated", "BranchDeleted"],
        "branch_patterns": [" main ", "", "main/releases/*", "main"],
        "enabled": true,
    })).await?;
    assert_eq!(log.name, "Log");
    assert_eq!(log.url.as_str(), "https://log.example.com/hook?token=abc");
    assert_eq!(log.event_types, [EventType::BranchDeleted, EventType::CommitCreated]);
    assert_eq!(log.branch_patterns, ["main", "main/releases/*"]);
    assert!(log.enabled);
    let build = add(&server, settings("Build", "https://ci.example.com/")).await?;
    assert_eq!(webhooks(&server).await?, [build.clone(), log.clone()], "by name");

    let changes = json!({
        "name": "Log", // Its own name isn't taken
        "url": "https://log.example.com/other",
        "event_types": enum_iterator::all::<EventType>().collect::<Vec<_>>(),
        "branch_patterns": [],
        "enabled": false,
    });
    let changed: Webhook = server.call(&server.url, Method::PATCH, &["webhooks"], "", Some(json!({ "webhook_id": log.id, "settings": changes }))).await?;
    assert_eq!(changed.id, log.id);
    assert_eq!(changed.url.as_str(), "https://log.example.com/other");
    assert_eq!(changed.event_types, enum_iterator::all::<EventType>().collect::<Vec<_>>());
    assert_eq!(changed.branch_patterns, Vec::<String>::new());
    assert!(!changed.enabled);
    assert_eq!(webhooks(&server).await?, [build.clone(), changed]);

    server.call::<Value>(&server.url, Method::DELETE, &["webhooks", &log.id.to_string()], "", None).await?;
    assert_eq!(webhooks(&server).await?, [build]);

    let gone = "That webhook no longer exists";
    let body = json!({ "webhook_id": log.id, "settings": settings("Log", "https://log.example.com/") });
    assert_refused(&server, Method::PATCH, &["webhooks"], Some(body), StatusCode::NOT_FOUND, gone).await?;
    assert_refused(&server, Method::DELETE, &["webhooks", &log.id.to_string()], None, StatusCode::NOT_FOUND, gone).await
}

#[tokio::test]
async fn settings_that_cannot_work_are_refused() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let build = add(&server, settings("Build", "https://ci.example.com/")).await?;
    let log = add(&server, settings("Log", "https://log.example.com/")).await?;

    let good = settings("New", "https://new.example.com/");
    let private = "This server doesn't let webhooks send to private addresses";
    for (refused, status, message) in [
        (with(good.clone(), "name", json!(" ")), StatusCode::BAD_REQUEST, "Enter a name for the webhook"),
        (with(good.clone(), "name", json!(" Log")), StatusCode::CONFLICT, "A webhook with that name already exists"),
        (with(good.clone(), "url", json!("new.example.com")), StatusCode::BAD_REQUEST, "Enter a full address"),
        (with(good.clone(), "url", json!("http://localhost:8080/")), StatusCode::BAD_REQUEST, private),
        (with(good.clone(), "url", json!("http://192.168.1.20/")), StatusCode::BAD_REQUEST, private),
        (with(good.clone(), "event_types", json!([])), StatusCode::BAD_REQUEST, "Choose at least one event"),
        (with(good.clone(), "branch_patterns", json!(["main", "!main/x"])), StatusCode::BAD_REQUEST, "Branch patterns can't start with !"),
    ] {
        let created = json!({ "settings": refused });
        assert_refused(&server, Method::POST, &["webhooks"], Some(created), status, message).await?;
        let updated = json!({ "webhook_id": build.id, "settings": refused });
        assert_refused(&server, Method::PATCH, &["webhooks"], Some(updated), status, message).await?;
    }

    let unknown = with(good, "event_types", json!(["CommitExploded"]));
    let (status, _) = server.send_json(&server.url, Method::POST, &["webhooks"], Some(json!({ "settings": unknown }))).await?;
    assert!(!status.is_success(), "An unknown event was accepted");
    assert_eq!(webhooks(&server).await?, [build, log]);
    Ok(())
}

#[tokio::test]
async fn private_addresses_can_be_allowed() -> Result<(), anyhow::Error> {
    let server = TestServer::start_with(|config| config.webhook_private_addresses = true).await?;
    for (name, url) in [("Local", "http://localhost:8080/hook"), ("Network", "http://192.168.1.20/hook")] {
        assert_eq!(add(&server, settings(name, url)).await?.url.as_str(), url);
    }
    Ok(())
}

#[tokio::test]
async fn webhooks_need_their_permissions() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let build = add(&server, settings("Build", "https://ci.example.com/")).await?;
    let role = server.add_role("Auditor", &[PermissionType::WebhookList]).await?;
    let auditor = server.add_user("auditor@example.com", role).await?;

    let listed: Vec<Webhook> = server.call(&auditor.url, Method::GET, &["webhooks"], "", None).await?;
    assert_eq!(listed, std::slice::from_ref(&build));

    let changes = settings("Changed", "https://changed.example.com/");
    let id = build.id.to_string();
    for (method, path, body) in [
        (Method::POST, vec!["webhooks"], Some(json!({ "settings": changes }))),
        (Method::PATCH, vec!["webhooks"], Some(json!({ "webhook_id": build.id, "settings": changes }))),
        (Method::DELETE, vec!["webhooks", &id], None),
        (Method::POST, vec!["webhooks", "test"], Some(json!({ "webhook_id": build.id }))),
    ] {
        let (status, _) = server.send_json(&auditor.url, method.clone(), &path, body).await?;
        assert_eq!(status, StatusCode::FORBIDDEN, "{method} {path:?}");
    }
    assert_eq!(webhooks(&server).await?, [build]);
    Ok(())
}

#[tokio::test]
async fn developers_cannot_see_webhooks() -> Result<(), anyhow::Error> {
    let server = TestServer::start().await?;
    let developer = server.add_developer("dev@example.com").await?;
    let (status, _) = server.send_json(&developer.url, Method::GET, &["webhooks"], None).await?;
    assert_eq!(status, StatusCode::FORBIDDEN);
    Ok(())
}

#[tokio::test]
async fn a_commit_is_sent_to_the_webhooks_that_chose_it() -> Result<(), anyhow::Error> {
    let server = TestServer::start_with(|config| config.webhook_private_addresses = true).await?;
    let endpoint = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(204)).mount(&endpoint).await;
    add(&server, settings("Build", &format!("{}/build", endpoint.uri()))).await?;
    add(&server, with(settings("Releases", &format!("{}/releases", endpoint.uri())), "branch_patterns", json!(["main/releases/*"]))).await?;

    let mut listener = server.events.subscribe();
    let ws = server.workspace("ws").await?;
    write_tree(&ws, &Tree::new().file("readme.txt", "Read me"))?;
    commit_all(&ws, "Base").await?;
    let event = listener.try_recv()?;

    let requests = timeout(Duration::from_secs(10), async {
        loop {
            let requests = endpoint.received_requests().await.unwrap();
            if !requests.is_empty() {
                return requests;
            }
            sleep(Duration::from_millis(10)).await;
        }
    }).await?;
    let [request] = requests.as_slice() else { panic!("Expected one request, got {requests:?}") };
    assert_eq!(request.url.path(), "/build");
    assert_eq!(request.body_json::<Value>()?, serde_json::to_value(&*event)?);
    Ok(())
}

async fn test(server: &TestServer, webhook: &Webhook) -> Result<WebhookTestResult, anyhow::Error> {
    server.call(&server.url, Method::POST, &["webhooks", "test"], "", Some(json!({ "webhook_id": webhook.id }))).await
}

#[tokio::test]
async fn a_test_event_is_sent_to_only_its_webhook_even_if_disabled() -> Result<(), anyhow::Error> {
    let server = TestServer::start_with(|config| config.webhook_private_addresses = true).await?;
    let endpoint = MockServer::start().await;
    Mock::given(any()).respond_with(ResponseTemplate::new(204)).mount(&endpoint).await;
    add(&server, settings("Log", &format!("{}/log", endpoint.uri()))).await?;
    let build = add(&server, with(settings("Build", &format!("{}/build", endpoint.uri())), "enabled", json!(false))).await?;

    let mut listener = server.events.subscribe();
    assert_eq!(test(&server, &build).await?, WebhookTestResult::Received { answer: "204 No Content".to_owned() });
    assert!(listener.try_recv().is_err(), "A test event was published");

    let requests = endpoint.received_requests().await.unwrap();
    let [request] = requests.as_slice() else { panic!("Expected one request, got {requests:?}") };
    assert_eq!(request.url.path(), "/build");
    let event = request.body_json::<Value>()?;
    assert_eq!(event["type"], "Test");
    assert_eq!(event["data"], json!({}));
    assert!(event["user_id"].is_string(), "{event}");
    Ok(())
}

#[tokio::test]
async fn a_failed_test_says_why() -> Result<(), anyhow::Error> {
    let server = TestServer::start_with(|config| config.webhook_private_addresses = true).await?;
    let endpoint = MockServer::start().await; // It answers 404 to everything
    let build = add(&server, settings("Build", &endpoint.uri())).await?;
    assert_eq!(test(&server, &build).await?, WebhookTestResult::Failed { reason: "it answered 404 Not Found".to_owned() });

    server.call::<Value>(&server.url, Method::DELETE, &["webhooks", &build.id.to_string()], "", None).await?;
    let body = json!({ "webhook_id": build.id });
    assert_refused(&server, Method::POST, &["webhooks", "test"], Some(body), StatusCode::NOT_FOUND, "That webhook no longer exists").await
}
