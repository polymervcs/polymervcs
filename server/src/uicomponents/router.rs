use dioxus::prelude::*;

use crate::uicomponents::{home::Home, navbar::Navbar};

#[derive(Debug, Clone, Routable, PartialEq)]
#[rustfmt::skip]
pub enum Router {
    #[layout(Navbar)]
    #[route("/")]
    Home {},
}