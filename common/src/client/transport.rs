use std::sync::LazyLock;

use reqwest::{Client, RequestBuilder, Response, Version};

use crate::REQUEST_TIMEOUT;

// Shared so requests reuse connections, which matters most for QUIC's handshake. Built inside the async runtime, since
// its QUIC endpoint needs one.
#[expect(clippy::expect_used, reason = "building fails only when the TLS backend can't start, which install_crypto_provider rules out, and a request can't be made without it")]
static CLIENT: LazyLock<Client> = LazyLock::new(|| {
    Client::builder().connect_timeout(REQUEST_TIMEOUT).build().expect("Failed to build the HTTP client")
});

pub(crate) fn client() -> &'static Client {
    &CLIENT
}

pub(crate) trait SendToServer: Sized {
    // Sends over HTTP/3 to servers with TLS, which always serve it. Servers without TLS, reached by IP address, get
    // HTTP/1.1, since HTTP/3 needs TLS.
    async fn send_to_server(self) -> reqwest::Result<Response>;
}

impl SendToServer for RequestBuilder {
    async fn send_to_server(self) -> reqwest::Result<Response> {
        let (client, request) = self.build_split();
        let mut request = request?;
        if request.url().scheme() == "https" {
            *request.version_mut() = Version::HTTP_3;
        }
        client.execute(request).await
    }
}

#[cfg(test)]
#[path = "../../../test/common/unit/client/transport.rs"]
mod tests;
