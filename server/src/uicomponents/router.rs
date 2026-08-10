use dioxus::prelude::*;

use crate::api::init::get_needs_init;
use crate::uicomponents::{home::Home, init::Init, navbar::Navbar};

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
pub enum Router {
    #[layout(ForceRedirect)]
    #[route("/init")]
    Init {},
    #[layout(Navbar)]
    #[route("/")]
    Home {},
}

#[component]
fn ForceRedirect() -> Element {
    let navigator = use_navigator();
    let path = use_route();
    let needs_init = use_server_future(get_needs_init)?;
    let mut redirect = use_signal(|| Option::None::<Option<Router>>);

    use_effect(move || {
        match (&path, &*needs_init.read()) {
            (Router::Init {}, Some(Ok(false))) => {
                redirect.set(Some(Some(Router::Home{})));
                navigator.replace(Router::Home{});
            },
            (_, Some(Ok(true))) => {
                redirect.set(Some(Some(Router::Init{})));
                 navigator.replace(Router::Init{});
            },
            (_, _) => {
                redirect.set(Some(None));
            }
        }
    });

    if let None = &*redirect.read() {
        return rsx! { };
    }

    rsx! {
        Outlet::<Router> {}
    }
}
