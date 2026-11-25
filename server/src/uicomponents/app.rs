use dioxus::prelude::*;

const FAVICON: Asset = asset!("/assets/favicon.ico");
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");
const ALLO_FONT: Asset = asset!("/assets/allo-font", AssetOptions::folder());

use crate::uicomponents::hooks::uselocalstorageloginsession::use_login_session_context;
use crate::uicomponents::router::Router;

#[component]
pub(crate) fn App() -> Element {
    use_login_session_context();

    rsx! {
        document::Link { rel: "icon", href: FAVICON }
        document::Link { rel: "stylesheet", href: "{ALLO_FONT}/allo.css" }
        document::Link { rel: "stylesheet", href: TAILWIND_CSS } document::Link { rel: "stylesheet", href: TAILWIND_CSS }
        
        Router::<Router> {}
    }
}