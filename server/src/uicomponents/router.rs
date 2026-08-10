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

#[component]
fn RequireInit() -> Element {
    let needs_init = use_server_future(get_needs_init)?;
    let navigator = use_navigator();

    use_effect(move || {
        let Some(Ok(true)) = &*needs_init.read() else { return; };
        navigator.replace(Router::Init {});
    });

    if let Some(Ok(true)) = &*needs_init.read() {
        return rsx! { };
    }

    rsx! {
        Outlet::<Router> {}
    }
}
