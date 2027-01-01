use dioxus::prelude::*;

use crate::api::init::get_needs_init;
use crate::uicomponents::hooks::uselocalstorageloginsession::set_bearer_headers;
use crate::uicomponents::hooks::{uselocalstorageloginsession::{use_local_storage_login_session}, useloginsessionrefresher::{refresh_if_expiring, use_login_session_refresher}};
use crate::uicomponents::{routes::{forgotpassword::ForgotPassword, home::Home, init::Init, invite::Invite, lockrules::LockRules, locks::Locks, resetpassword::ResetPassword, rolepermissions::RolePermissions, serviceusers::ServiceUsers, signin::Signin, user::User, users::Users, webhooks::Webhooks}, navbar::Navbar};

pub use route::Router;

// dioxus-router-macro 0.7.10's Routable derive wraps each dynamic segment's parse error in a `RouterMatchError`
// variant. A `String` segment's parse error is `Infallible`, so rustc reports that wrapping call as unreachable.
// The derive's output lands next to the enum, so this module scopes the allow to the enum and its derived code.
#[allow(unreachable_code)]
mod route {
    use super::*;

    #[derive(Debug, Clone, Routable, PartialEq, Eq)]
    #[rustfmt::skip]
    pub enum Router {
        #[route("/invite/:token")]
        Invite { token: String },
        #[route("/resetpassword/:token")]
        ResetPassword { token: String },
        #[layout(ForceRedirect)]
        #[route("/init")]
        Init,
        #[route("/signin")]
        Signin,
        #[route("/forgotpassword")]
        ForgotPassword,
        #[layout(Navbar)]
        #[route("/")]
        Home,
        #[route("/users")]
        Users,
        #[route("/serviceusers")]
        ServiceUsers,
        #[route("/rolepermissions")]
        RolePermissions,
        #[route("/lockrules")]
        LockRules,
        #[route("/locks")]
        Locks,
        #[route("/webhooks")]
        Webhooks,
        #[route("/user")]
        User,
    }
}

#[component]
fn ForceRedirect() -> Element {    
    let local_storage_login_session = use_local_storage_login_session();
    use_login_session_refresher(local_storage_login_session);
    let navigator = use_navigator();
    let needs_init = use_resource(get_needs_init);
    let mut redirect = use_signal(|| Option::None::<Option<Router>>);

    let path: Router = use_route();

    let valid_session = use_resource(move || async move {
        // Wait for local storage, rather than reporting no session before it has been read. This reruns once it loads.
        if !local_storage_login_session.loaded() { return std::future::pending().await; }

        refresh_if_expiring(local_storage_login_session).await;
        let Some(login_session) = local_storage_login_session.get() else { return None; };
        set_bearer_headers(Some(login_session.clone()));
        Some(login_session)
    });

    use_effect(move || {
        let Some(needs_init) = &*needs_init.read() else { return; };
        match (needs_init, &path) {
            // Init redirects
            (Ok(true), Router::Init) => {
                redirect.set(Some(None));
                return;
            },
            (Ok(true), _) => {
                redirect.set(Some(Some(Router::Init)));
                navigator.replace(Router::Init);
                return;
            },
            (Err(err), _) => { 
                error!("{err}");
                redirect.set(Some(None));
                return;
            },
            (_, _) => { }
        };

        let Some(session_valid) = &*valid_session.read() else { return; };

        match (session_valid, &path) {
            // Invite redirects
            (None, Router::Invite { token: _ }) => {
                redirect.set(Some(None));
            },
            (_, Router::Invite { token: _ }) => {
                redirect.set(Some(Some(Router::Home)));
                navigator.replace(Router::Home);
            },

            // Signin redirects
            (None, Router::Signin) => {
                redirect.set(Some(None));
            },
            (_, Router::Signin) => {
                redirect.set(Some(Some(Router::Home)));
                navigator.replace(Router::Home);
            },

            // Forgot password redirects
            (None, Router::ForgotPassword) => {
                redirect.set(Some(None));
            },
            (_, Router::ForgotPassword) => {
                redirect.set(Some(Some(Router::Home)));
                navigator.replace(Router::Home);
            },

            // Protected Redirects
            (None, Router::Init) => {
                redirect.set(Some(Some(Router::Signin)));
                navigator.replace(Router::Signin);
            },
            (Some(_), Router::Init) => {
                redirect.set(Some(Some(Router::Home)));
                navigator.replace(Router::Home);
            },
            (None, _) => {
                redirect.set(Some(Some(Router::Signin)));
                navigator.replace(Router::Signin);
            },
            (Some(_), _) => {
                redirect.set(Some(None));
            },
        };
    });

    if let None = &*redirect.read() {
        return rsx! { };
    }

    rsx! {
        Outlet::<Router> {}
    }
}
