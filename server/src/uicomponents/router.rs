use dioxus::prelude::*;

use crate::api::init::get_needs_init;
use crate::api::session::post_session;
use crate::uicomponents::hooks::{uselocalstorageloginsession::use_local_storage_login_session, useloginsessionrefresher::use_login_session_refresher};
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
    #[route("/")]
    Home,
}

#[component]
fn ForceRedirect() -> Element {    
    let mut local_storage_login_session = use_local_storage_login_session();
    use_login_session_refresher(local_storage_login_session);
    let navigator = use_navigator();
    let needs_init = use_server_future(get_needs_init)?;
    let mut redirect = use_signal(|| Option::None::<Option<Router>>);

    let path: Router = use_route();

    let session_valid = use_resource(move || async move {
        let Some(login_session) = local_storage_login_session.get() else { return false; };

        if post_session(login_session.access_token).await.unwrap_or(false) {
            return true;
        }

        local_storage_login_session.set(None);
        false
    });

    use_effect(move || {
        match (&*needs_init.read(), &*session_valid.read(), &path) {
            (Some(Ok(true)), _, Router::Init) => { },
            (Some(Ok(true)), _, _) => {
                redirect.set(Some(Some(Router::Init)));
                navigator.replace(Router::Init);
            },
            (Some(Ok(false)), Some(true), Router::Signin) => {
                redirect.set(Some(Some(Router::Home)));
                navigator.replace(Router::Home);
            },
            (Some(Ok(false)), Some(false), Router::Signin) => { 
                redirect.set(Some(None));
            },
            (Some(Ok(false)), Some(false), _) => { 
                redirect.set(Some(Some(Router::Signin)));
                navigator.replace(Router::Signin);
            },
            (_, _, _) => { }, 
        };
    });

    if let None = &*redirect.read() {
        return rsx! { };
    }

    rsx! {
        Outlet::<Router> {}
    }
}
