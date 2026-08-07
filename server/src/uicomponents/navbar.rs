use dioxus::prelude::*;

use crate::uicomponents::router::Router;

/// Shared navbar component.
#[component]
pub fn Navbar() -> Element {
    rsx! {
        div {
            id: "navbar",
            Link {
                to: Router::Home {},
                "Home"
            }
        }

        Outlet::<Router> {}
    }
}
