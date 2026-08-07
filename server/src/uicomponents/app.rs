use dioxus::{fullstack::{WebSocketOptions, use_websocket}, prelude::*};

const FAVICON: Asset = asset!("/assets/favicon.ico");
const MAIN_CSS: Asset = asset!("/assets/main.css");
const TAILWIND_CSS: Asset = asset!("/assets/tailwind.css");

use crate::uicomponents::router::Router;

#[component]
pub(crate) fn App() -> Element {    
    rsx! {        
        document::Link { rel: "icon", href: FAVICON }
        document::Link { rel: "stylesheet", href: MAIN_CSS } document::Link { rel: "stylesheet", href: TAILWIND_CSS }
        Router::<Router> {}
    }
}