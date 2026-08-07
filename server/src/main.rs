mod api;
#[cfg(feature = "server")]
mod serverconfig;
mod uicomponents;

#[cfg(feature = "server")]
mod blobstorage;
#[cfg(feature = "server")]
mod db;
#[cfg(feature = "server")]
mod login;
mod serverstate;
#[cfg(feature = "server")]
mod serve;

fn main() {
    #[cfg(feature = "server")]
    {
        dioxus::logger::tracing::info!("Starting Polymer VCS Server");
        dotenv::dotenv().unwrap();
        dioxus::serve(crate::serve::serve);
    }
    
    #[cfg(not(feature = "server"))]
    dioxus::launch(uicomponents::app::App);
}