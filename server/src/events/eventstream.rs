use std::sync::Arc;

use axum::BoxError;
use common::auth::IAuth;
use dioxus::{fullstack::headers::{Authorization, authorization::Bearer}, prelude::*};
use futures_util::{Stream, stream};
use serde_json::Value;
use tokio::sync::broadcast::{self, error::RecvError};

use crate::{events::event::Event, serverstate::ServerAuth};

struct EventStream {
    auth: ServerAuth,
    bearer: Authorization<Bearer>,
    listener: broadcast::Receiver<Arc<Event>>,
}

pub(crate) fn event_stream(auth: ServerAuth, bearer: Authorization<Bearer>, listener: broadcast::Receiver<Arc<Event>>) -> impl Stream<Item = Result<Value, BoxError>> + Send + 'static {
    stream::unfold(EventStream { auth, bearer, listener }, |mut stream| async move {
        let event = stream.next().await?;
        Some((serde_json::to_value(&*event).map_err(BoxError::from), stream))
    })
}

impl EventStream {
    async fn next(&mut self) -> Option<Arc<Event>> {
        loop {
            match self.listener.recv().await {
                Ok(event) => {
                    // Checked again for each, as a stream can outlast the token, the role or the user it was opened with
                    if let Err(err) = self.auth.authorize_stream_events(&self.bearer).await {
                        info!("Ended an event stream: {err:#}");
                        return None;
                    }
                    return Some(event);
                },
                Err(RecvError::Lagged(missed)) => warn!("Events came faster than a reader took them, so {missed} weren't streamed to it"),
                Err(RecvError::Closed) => return None,
            }
        }
    }
}
