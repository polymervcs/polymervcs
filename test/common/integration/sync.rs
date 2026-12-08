//! Reading the server's sync response.

use std::collections::HashMap;

use bytes::Bytes;
use common::clientargs::SyncResponse;
use dioxus::fullstack::{
    CborEncoding, CborStream, ClientRequest, FromResponse, Method, StreamingError, decode_stream_frame, set_server_url,
};
use rstest::rstest;
use wiremock::{
    Mock, MockServer, ResponseTemplate,
    matchers::{method, path},
};

/// A sync response whose only frame header claims `len` bytes, followed by 100 bytes.
fn response_claiming(len: u64) -> Vec<u8> {
    let mut response = vec![0x82, 127];
    response.extend_from_slice(&len.to_be_bytes());
    response.extend_from_slice(&[0; 100]);
    response
}

/// `decode_stream_frame`, which reads a whole sync response, used to add the frame header's own length to the length
/// the header claims, which overflowed (a panic) for a length near `u64::MAX`.
#[rstest]
#[case::longer_than_the_response(1000)]
#[case::wrapping_to_0_when_the_header_is_added(u64::MAX - 9)]
#[case::max(u64::MAX)]
fn a_frame_claiming_more_than_the_response_holds_fails_to_decode(#[case] len: u64) {
    assert!(decode_stream_frame::<SyncResponse, CborEncoding>(Bytes::from(response_claiming(len))).is_none());
}

/// The same overflow, in the other way to read the response: dioxus's typed stream (`FromResponse`), which the client
/// doesn't use today. Responses have no maximum frame size (the client trusts its server, and a sync response can be
/// any size), so only the overflow check stops these.
#[rstest]
#[tokio::test]
async fn a_streamed_frame_claiming_an_impossible_length_fails_to_decode(
    #[values(u64::MAX - 9, u64::MAX)] len: u64,
) -> Result<(), anyhow::Error> {
    common::install_crypto_provider();
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/api/v1/sync"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes(response_claiming(len)))
        .expect(1)
        .mount(&server)
        .await;
    set_server_url(Box::leak(server.uri().into_boxed_str()));

    let response = ClientRequest::new(Method::POST, "/api/v1/sync".to_owned(), &HashMap::<String, String>::new())
        .send_empty_body()
        .await?;
    let mut stream = CborStream::<SyncResponse>::from_response(response).await?;
    assert_eq!(stream.next().await.map(Result::err), Some(Some(StreamingError::Decoding)));
    assert!(stream.next().await.is_none(), "the stream didn't end");
    server.verify().await;
    Ok(())
}
