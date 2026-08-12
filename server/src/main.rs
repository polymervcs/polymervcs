mod api;
#[cfg(feature = "server")]
mod serverconfig;
mod uicomponents;

#[cfg(feature = "server")]
mod auth;
#[cfg(feature = "server")]
mod blobstorage;
#[cfg(feature = "server")]
mod db;
mod localstorage;
#[cfg(feature = "server")]
mod mailer;
mod serverstate;
#[cfg(feature = "server")]
mod serve;

fn main() {
    #[cfg(feature = "server")]
    {
        use dioxus::logger::{tracing::{Level, info}, init};

        init(Level::INFO).expect("logger failed to init");
        info!("Starting Polymer VCS Server");
        dotenv::dotenv().unwrap();
        dioxus::serve(crate::serve::serve);
    }
    
    #[cfg(not(feature = "server"))]
    dioxus::launch(uicomponents::app::App);
}