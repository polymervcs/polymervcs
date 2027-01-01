#[cfg(feature = "server")]
use common::auth::IAuth;
#[cfg(feature = "server")]
use dioxus::fullstack::{extract::Extension, TypedHeader, headers::{Authorization, authorization::Bearer}};
use dioxus::{fullstack::ServerEvents, prelude::*};
use serde_json::Value;

#[cfg(feature = "server")]
use crate::{events::{events::Events, eventstream::event_stream}, serverstate::ServerAuth};

#[get("/api/v1/events",
    Extension(auth): Extension<ServerAuth>,
    Extension(events): Extension<Events>,
    TypedHeader(bearer): TypedHeader<Authorization<Bearer>>
)]
pub(crate) async fn get_events() -> Result<ServerEvents<Value>, anyhow::Error> {
    auth.authorize_stream_events(&bearer).await?;
    Ok(ServerEvents::from_stream(event_stream(auth, bearer, events.subscribe())))
}
