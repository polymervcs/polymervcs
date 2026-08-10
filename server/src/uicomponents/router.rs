use dioxus::prelude::*;

use crate::api::init::get_needs_init;
use crate::uicomponents::{home::Home, init::Init, navbar::Navbar};

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
pub enum Router {
    #[route("/init")]
    Init {},

    #[layout(RequireInit)]
    #[layout(Navbar)]
    #[route("/")]
    Home {},
}

/// Sends the user to [`Router::Init`] until the server has at least one user.
/// Wraps every route except [`Router::Init`] itself, which would otherwise
/// redirect to itself forever.
#[component]
fn RequireInit() -> Element {
    let needs_init = use_server_future(get_needs_init)?;
    let navigator = use_navigator();

    use_effect(move || {
        if let Some(Ok(true)) = &*needs_init.read() {
            navigator.replace(Router::Init {});
        }
    });

    // The redirect only lands once the effect runs, so hold back the route's
    // own content rather than flashing it behind the setup page.
    if let Some(Ok(true)) = &*needs_init.read() {
        return rsx! {};
    }

    rsx! {
        Outlet::<Router> {}
    }
}
