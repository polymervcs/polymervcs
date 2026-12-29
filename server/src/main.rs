mod api;
#[cfg(feature = "server")]
mod auth;
#[cfg(feature = "server")]
mod db;
#[cfg(feature = "server")]
#[cfg_attr(not(test), expect(dead_code, reason = "no operation publishes events yet, and nothing listens for them"))]
mod events;
#[cfg(feature = "server")]
mod serverconfig;
mod uicomponents;

#[cfg(feature = "server")]
mod blobstorage;
#[cfg(feature = "server")]
mod certs;
#[cfg(feature = "server")]
mod http3;
#[cfg(feature = "server")]
mod mailer;
#[cfg(feature = "server")]
mod serverstate;
#[cfg(feature = "server")]
mod serve;
#[cfg(feature = "server")]
mod updatecheck;

#[cfg(all(test, feature = "server"))]
#[path = "../../test/server/e2e/mod.rs"]
mod e2e;

#[cfg(feature = "server")]
#[global_allocator]
static GLOBAL: mimalloc::MiMalloc = mimalloc::MiMalloc;

fn main() {
    #[cfg(feature = "server")]
    {
        use dioxus::logger::{tracing::{Level, info}, init};

        common::install_crypto_provider();
        #[expect(clippy::expect_used, reason = "it only fails when a logger is already set, and nothing has set one yet")]
        init(Level::INFO).expect("logger failed to init");
        info!("Starting Polymer VCS Server");
        crate::serve::launch();
    }
    
    #[cfg(not(feature = "server"))]
    dioxus::launch(uicomponents::app::App);
}