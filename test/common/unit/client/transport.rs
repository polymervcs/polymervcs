//! `SendToServer::send_to_server`: a server without TLS (`http://`) is sent HTTP/1.1 over TCP, one with TLS
//! (`https://`) HTTP/3 over QUIC (UDP), and the request is otherwise sent as the builder made it (method, headers,
//! body, timeout), or not at all when it couldn't be built.
//!
//! The protocol is checked on the wire, with a bare TCP listener or UDP socket on `127.0.0.1` in place of a server.

use std::time::Duration;

use rstest::rstest;
use serde_json::json;
use tokio::{
    io::{AsyncReadExt, AsyncWriteExt},
    net::{TcpListener, UdpSocket},
};
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{body_json, header, method, path, query_param},
};

use super::*;

/// How long a test waits for something it expects to arrive.
const WAIT: Duration = Duration::from_secs(5);

/// Reads one request's head (up to the blank line) from a connection accepted on `listener`, answers it with a 200
/// and `ok`, and gives the head back.
async fn answer_one(listener: TcpListener) -> Result<String, anyhow::Error> {
    let (mut stream, _) = listener.accept().await?;
    let mut head = Vec::new();
    let mut buffer = [0; 1024];
    while !head.windows(4).any(|window| window == b"\r\n\r\n") {
        let read = stream.read(&mut buffer).await?;
        anyhow::ensure!(read > 0, "the connection closed before the request's head ended");
        head.extend_from_slice(&buffer[..read]);
    }
    stream.write_all(b"HTTP/1.1 200 OK\r\ncontent-length: 2\r\nconnection: close\r\n\r\nok").await?;
    stream.shutdown().await?;
    Ok(String::from_utf8(head)?)
}

#[rstest]
#[case::get("GET")]
#[case::post("POST")]
#[case::patch("PATCH")]
#[case::delete("DELETE")]
#[tokio::test]
async fn sends_http_1_1_without_tls(#[case] method: &str) -> Result<(), anyhow::Error> {
    crate::install_crypto_provider();
    let listener = TcpListener::bind("127.0.0.1:0").await?;
    let address = listener.local_addr()?;
    let server = tokio::spawn(answer_one(listener));

    let request = client().request(method.parse()?, format!("http://{address}/api/v1/thing"));
    let response = tokio::time::timeout(WAIT, request.send_to_server()).await??;
    let head = tokio::time::timeout(WAIT, server).await???;

    assert!(
        head.starts_with(&format!("{method} /api/v1/thing HTTP/1.1\r\n")),
        "request head: {head:?}",
    );
    assert_eq!(response.version(), Version::HTTP_11);
    assert_eq!(response.text().await?, "ok");
    Ok(())
}

/// The mock server could speak HTTP/2 without TLS too (it takes either), but is asked HTTP/1.1.
#[tokio::test]
async fn a_server_that_speaks_http_2_is_still_sent_http_1_1() -> Result<(), anyhow::Error> {
    crate::install_crypto_provider();
    let server = MockServer::start().await;
    Mock::given(method("GET")).respond_with(ResponseTemplate::new(200)).expect(1).mount(&server).await;

    let response = client().get(server.uri()).send_to_server().await?;
    assert_eq!(response.version(), Version::HTTP_11);
    server.verify().await;
    Ok(())
}

/// A request to `https://` goes out as a QUIC packet to the server's UDP port, and nothing connects over TCP.
#[tokio::test]
async fn sends_http_3_with_tls() -> Result<(), anyhow::Error> {
    crate::install_crypto_provider();
    let udp = UdpSocket::bind("127.0.0.1:0").await?;
    let address = udp.local_addr()?;
    // The same port over TCP, which an HTTP/1.1 or HTTP/2 request would connect to.
    let tcp = TcpListener::bind(address).await?;

    // Never answered: dropped once the test has seen what it sent.
    let request = tokio::spawn(client().get(format!("https://{address}/api/v1/thing")).send_to_server());

    let mut packet = vec![0; 65_536];
    let received = tokio::select! {
        received = udp.recv(&mut packet) => received?,
        accepted = tcp.accept() => anyhow::bail!("a TCP connection came from {}", accepted?.1),
        () = tokio::time::sleep(WAIT) => anyhow::bail!("nothing was sent within {WAIT:?}"),
    };
    request.abort();

    // A QUIC Initial packet: a long header (its top bit set, then the fixed bit), QUIC version 1, and padded to at
    // least 1,200 bytes (RFC 9000, sections 17.2 and 14.1).
    let packet = &packet[..received];
    assert_eq!(packet[0] & 0xc0, 0xc0, "first byte: {:#04x}", packet[0]);
    assert_eq!(packet[1..5], [0, 0, 0, 1]);
    assert!(received >= 1200, "{received} bytes");
    Ok(())
}

/// `build_split` takes the request apart from the client; what the builder set still goes with it.
#[tokio::test]
async fn sends_what_the_builder_set() -> Result<(), anyhow::Error> {
    crate::install_crypto_provider();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/lock"))
        .and(query_param("branch", "7"))
        .and(header("authorization", "Bearer token"))
        .and(body_json(json!({ "paths": ["a.png"] })))
        .respond_with(ResponseTemplate::new(201))
        .expect(1)
        .mount(&server)
        .await;

    let response = client()
        .post(format!("{}/api/v1/lock?branch=7", server.uri()))
        .bearer_auth("token")
        .json(&json!({ "paths": ["a.png"] }))
        .send_to_server()
        .await?;
    assert_eq!(response.status().as_u16(), 201);
    server.verify().await;
    Ok(())
}

#[tokio::test]
async fn keeps_the_builders_timeout() -> Result<(), anyhow::Error> {
    crate::install_crypto_provider();
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .respond_with(ResponseTemplate::new(200).set_delay(Duration::from_secs(30)))
        .mount(&server)
        .await;

    let sent = tokio::time::timeout(
        WAIT,
        client().get(server.uri()).timeout(Duration::from_millis(100)).send_to_server(),
    )
    .await?;
    let err = sent.unwrap_err();
    assert!(err.is_timeout(), "{err:?}");
    Ok(())
}

/// A request the builder couldn't make is an error, and nothing is sent.
#[rstest]
#[case::not_a_url("not a url")]
#[case::no_host("http://")]
#[case::bad_port("http://127.0.0.1:99999/")]
#[tokio::test]
async fn a_request_that_cant_be_built_is_an_error(#[case] url: &str) {
    crate::install_crypto_provider();
    let err = client().get(url).send_to_server().await.unwrap_err();
    assert!(err.is_builder(), "{err:?}");
}

#[tokio::test]
async fn a_header_that_cant_be_sent_is_an_error() {
    crate::install_crypto_provider();
    let err = client().get("http://127.0.0.1:1/").header("x-bad", "line\nbreak").send_to_server().await.unwrap_err();
    assert!(err.is_builder(), "{err:?}");
}
