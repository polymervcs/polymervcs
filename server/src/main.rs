mod api;
mod uicomponents;

#[cfg(feature = "server")]
mod command;
#[cfg(feature = "server")]
mod login;
#[cfg(feature = "server")]
mod serve;
mod serverstate;

fn main() {
    #[cfg(feature = "server")]
    dioxus::serve(crate::serve::serve);

    #[cfg(not(feature = "server"))]
    dioxus::launch(uicomponents::app::App);
}