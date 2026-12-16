//! `ServerErrorMessage::error_for_status_with_message`, against a mock server: a response that isn't a 4xx or 5xx
//! passes through untouched; a 4xx or 5xx whose body is JSON with a string `message` becomes an error with just that
//! message, as the server's errors are (`{"message": ..., "code": ...}`, from dioxus-fullstack's `ErrorPayload`); any
//! other 4xx or 5xx becomes an error naming the status and the URL.

use rstest::rstest;
use serde_json::json;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

use super::*;
use crate::client::transport::{SendToServer, client};

/// A mock server that answers one `GET /api/v1/thing` with `response`.
async fn server_answering(response: ResponseTemplate) -> MockServer {
    crate::install_crypto_provider();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/api/v1/thing"))
        .respond_with(response)
        .expect(1)
        .mount(&server)
        .await;
    server
}

fn url(server: &MockServer) -> String {
    format!("{}/api/v1/thing", server.uri())
}

/// Sends the request and runs `error_for_status_with_message` on the response.
async fn checked(server: &MockServer) -> Result<reqwest::Response, anyhow::Error> {
    let response = client().get(url(server)).send_to_server().await?;
    response.error_for_status_with_message().await
}

/// The error's text for a server answering with `response`, or `None` when the response passed through.
async fn error_text(response: ResponseTemplate) -> Result<Option<String>, anyhow::Error> {
    let server = server_answering(response).await;
    let text = checked(&server).await.err().map(|err| format!("{err:#}"));
    server.verify().await;
    Ok(text)
}

fn generic(server: &MockServer, status: &str) -> String {
    format!("HTTP status {status} for url ({})", url(server))
}

mod passes_through {
    use super::*;

    #[rstest]
    #[case::ok(200)]
    #[case::created(201)]
    #[case::accepted(202)]
    #[case::no_content(204)]
    #[case::last_success(299)]
    #[case::multiple_choices_not_followed(300)]
    #[case::not_modified(304)]
    #[case::last_redirection(399)]
    #[tokio::test]
    async fn a_status_below_400(#[case] status: u16) -> Result<(), anyhow::Error> {
        let server = server_answering(ResponseTemplate::new(status)).await;
        let response = checked(&server).await?;
        assert_eq!(response.status().as_u16(), status);
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn with_its_body_still_to_read() -> Result<(), anyhow::Error> {
        let server = server_answering(ResponseTemplate::new(200).set_body_json(json!({ "value": 7 }))).await;
        let response = checked(&server).await?;
        assert_eq!(response.json::<serde_json::Value>().await?, json!({ "value": 7 }));
        server.verify().await;
        Ok(())
    }

    #[tokio::test]
    async fn a_success_whose_body_has_a_message() -> Result<(), anyhow::Error> {
        let body = json!({ "message": "not an error", "code": 200 });
        let server = server_answering(ResponseTemplate::new(200).set_body_json(body.clone())).await;
        let response = checked(&server).await?;
        assert_eq!(response.json::<serde_json::Value>().await?, body);
        server.verify().await;
        Ok(())
    }
}

mod uses_the_message {
    use super::*;

    #[rstest]
    #[case::bad_request(400)]
    #[case::unauthorized(401)]
    #[case::forbidden(403)]
    #[case::not_found(404)]
    #[case::conflict(409)]
    #[case::payload_too_large(413)]
    #[case::last_client_error(499)]
    #[case::internal_server_error(500)]
    #[case::service_unavailable(503)]
    #[case::last_server_error(599)]
    #[tokio::test]
    async fn of_an_error_status(#[case] status: u16) -> Result<(), anyhow::Error> {
        let body = json!({ "message": "The commit's parent no longer exists", "code": status });
        let text = error_text(ResponseTemplate::new(status).set_body_json(body)).await?;
        assert_eq!(text.as_deref(), Some("The commit's parent no longer exists"));
        Ok(())
    }

    /// As the server sends one for an error with details (`ErrorPayload`'s `data`).
    #[tokio::test]
    async fn with_other_fields_beside_it() -> Result<(), anyhow::Error> {
        let body = json!({ "message": "Invalid Bearer Token", "code": 400, "data": { "kind": "auth", "n": [1, 2] } });
        let text = error_text(ResponseTemplate::new(400).set_body_json(body)).await?;
        assert_eq!(text.as_deref(), Some("Invalid Bearer Token"));
        Ok(())
    }

    /// The content type isn't looked at, only the body.
    #[rstest]
    #[case::text_plain(ResponseTemplate::new(401).set_body_raw(r#"{"message":"Expired Refresh Token"}"#, "text/plain"))]
    #[case::none(ResponseTemplate::new(401).set_body_bytes(r#"{"message":"Expired Refresh Token"}"#))]
    #[tokio::test]
    async fn whatever_the_content_type(#[case] response: ResponseTemplate) -> Result<(), anyhow::Error> {
        let text = error_text(response).await?;
        assert_eq!(text.as_deref(), Some("Expired Refresh Token"));
        Ok(())
    }

    #[rstest]
    #[case::unicode("Le fichier « a.txt » est verrouillé 🔒")]
    #[case::multiline("first line\nsecond line")]
    #[case::json_escapes("a \"quoted\" \\ path")]
    #[tokio::test]
    async fn as_written(#[case] message: &str) -> Result<(), anyhow::Error> {
        let text = error_text(ResponseTemplate::new(500).set_body_json(json!({ "message": message }))).await?;
        assert_eq!(text.as_deref(), Some(message));
        Ok(())
    }

    /// The error is the message alone: no status, URL or other context a caller would have to strip.
    #[tokio::test]
    async fn with_no_cause_under_it() -> Result<(), anyhow::Error> {
        let server = server_answering(ResponseTemplate::new(409).set_body_json(json!({ "message": "Locked" }))).await;
        let err = checked(&server).await.unwrap_err();
        assert_eq!(err.chain().count(), 1);
        assert_eq!(err.to_string(), "Locked");
        server.verify().await;
        Ok(())
    }
}

mod gives_the_generic_error {
    use super::*;

    #[rstest]
    #[case::empty(ResponseTemplate::new(404), "404 Not Found")]
    #[case::plain_text(ResponseTemplate::new(500).set_body_string("Internal Server Error"), "500 Internal Server Error")]
    #[case::html(
        ResponseTemplate::new(502).set_body_raw("<html><body>Bad Gateway</body></html>", "text/html"),
        "502 Bad Gateway",
    )]
    #[case::not_json(ResponseTemplate::new(400).set_body_raw("{message: oops}", "application/json"), "400 Bad Request")]
    #[case::cut_off_json(
        ResponseTemplate::new(400).set_body_raw(r#"{"message": "Inval"#, "application/json"),
        "400 Bad Request",
    )]
    #[case::no_message(ResponseTemplate::new(403).set_body_json(json!({ "code": 403 })), "403 Forbidden")]
    #[case::message_in_another_case(
        ResponseTemplate::new(403).set_body_json(json!({ "Message": "Forbidden" })),
        "403 Forbidden",
    )]
    #[case::null_message(ResponseTemplate::new(401).set_body_json(json!({ "message": null })), "401 Unauthorized")]
    #[case::number_message(ResponseTemplate::new(401).set_body_json(json!({ "message": 401 })), "401 Unauthorized")]
    #[case::object_message(
        ResponseTemplate::new(401).set_body_json(json!({ "message": { "text": "no" } })),
        "401 Unauthorized",
    )]
    #[case::a_json_string(ResponseTemplate::new(500).set_body_json(json!("Internal")), "500 Internal Server Error")]
    #[case::a_json_array(
        ResponseTemplate::new(500).set_body_json(json!([{ "message": "Internal" }])),
        "500 Internal Server Error",
    )]
    #[case::not_utf8(
        ResponseTemplate::new(500).set_body_raw(b"{\"message\": \"\xff\"}".to_vec(), "application/json"),
        "500 Internal Server Error",
    )]
    #[case::unknown_status(ResponseTemplate::new(499), "499 <unknown status code>")]
    #[tokio::test]
    async fn for_a_body_without_a_string_message(
        #[case] response: ResponseTemplate,
        #[case] status: &str,
    ) -> Result<(), anyhow::Error> {
        let server = server_answering(response).await;
        let err = checked(&server).await.unwrap_err();
        assert_eq!(format!("{err:#}"), generic(&server, status));
        server.verify().await;
        Ok(())
    }

    /// The URL in the message is the request's whole URL, query included.
    #[tokio::test]
    async fn naming_the_url_asked_for() -> Result<(), anyhow::Error> {
        crate::install_crypto_provider();
        let server = MockServer::start().await;
        Mock::given(method("GET"))
            .and(path("/api/v1/branches/7"))
            .respond_with(ResponseTemplate::new(404))
            .expect(1)
            .mount(&server)
            .await;
        let url = format!("{}/api/v1/branches/7?since=3", server.uri());
        let response = client().get(&url).send_to_server().await?;
        let err = response.error_for_status_with_message().await.unwrap_err();
        assert_eq!(err.to_string(), format!("HTTP status 404 Not Found for url ({url})"));
        server.verify().await;
        Ok(())
    }
}
