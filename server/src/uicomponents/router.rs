use common::auth::loginsession::LoginSession;
use dioxus::prelude::*;
use dioxus_sdk::storage::use_singleton_persistent;

use crate::api::init::get_needs_init;
use crate::uicomponents::{routes::{home::Home, init::Init, signin::Signin}, navbar::Navbar};

#[derive(Debug, Clone, Routable, PartialEq, Eq)]
#[rustfmt::skip]
pub enum Router {
    #[layout(ForceRedirect)]
    #[route("/init")]
    Init,
    #[route("/signin")]
    Signin,
    #[layout(Navbar)]
    #[route("/home")]
    Home,
}

#[component]
fn ForceRedirect() -> Element {
    let login_session = use_singleton_persistent(|| Option::None::<LoginSession>);
    let navigator = use_navigator();
    let path: Router = use_route();
    let needs_init = use_server_future(get_needs_init)?;
    let mut redirect = use_signal(|| Option::None::<Option<Router>>);

    use_effect(move || {
        let needs_init = match &*needs_init.read() {
            Some(Ok(needs_init)) => *needs_init,
            _ => {
                redirect.set(Some(None));
                return;
            },
        };

        if needs_init && path != Router::Init {
            redirect.set(Some(Some(Router::Init{})));
            navigator.replace(Router::Init{});
            return;
        }

        let login_session = &*login_session.read();
        if let None = login_session {
            redirect.set(Some(Some(Router::Signin{})));
            navigator.replace(Router::Signin{});
            return;
        };

        redirect.set(Some(None));
    });

    if let None = &*redirect.read() {
        return rsx! { };
    }

    rsx! {
        Outlet::<Router> {}
    }
}
