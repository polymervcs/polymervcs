//! Sets up tracing for the GUI: everything goes to the console, as `dioxus::logger::init` did, and is also kept in a
//! bounded in-memory buffer that the Logs section of the settings shows as it arrives.

use std::{
    collections::VecDeque,
    fmt::{Debug, Write as _},
    sync::{Arc, LazyLock, Mutex, MutexGuard, PoisonError},
};

use jiff::ZonedDateTime;
use tokio::sync::watch;
use tracing::{
    Event, Level, Subscriber,
    field::{Field, Visit},
    subscriber::{SetGlobalDefaultError, set_global_default},
};
use tracing_subscriber::{EnvFilter, Layer, Registry, fmt, layer::{Context, SubscriberExt}};

/// The most lines kept. Older ones are dropped as new ones arrive, so the buffer can't grow without limit.
pub const CAPACITY: usize = 5000;

/// Always kept in the buffer whatever RUST_LOG says, at every level: the GUI's own crates.
const BUFFER_DIRECTIVES: [&str; 3] = ["pvcsgui=trace", "common=trace", "commonui=trace"];

/// One event tracing reported.
pub struct LogLine {
    /// Counts up from 0 over the whole run, so it stays unique after the buffer is cleared.
    pub id: u64,
    pub time: ZonedDateTime,
    pub level: Level,
    pub target: String,
    /// The message, then any other fields as ` name=value`.
    pub message: String,
}

struct Buffer {
    lines: VecDeque<Arc<LogLine>>,
    next_id: u64,
}

static BUFFER: Mutex<Buffer> = Mutex::new(Buffer { lines: VecDeque::new(), next_id: 0 });
/// Sent to after every change to [`BUFFER`]
static CHANGED: LazyLock<watch::Sender<()>> = LazyLock::new(|| watch::Sender::new(()));

fn buffer() -> MutexGuard<'static, Buffer> {
    // A panic while it was held can't leave it half changed, so the lines are still good
    BUFFER.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The lines kept, oldest first.
pub fn lines() -> Vec<Arc<LogLine>> {
    buffer().lines.iter().cloned().collect()
}

/// Drops every line kept so far.
pub fn clear() {
    buffer().lines.clear();
    CHANGED.send_replace(());
}

/// Marked changed whenever a line is added or the lines are cleared. Changes since it was made are seen; earlier ones
/// aren't.
pub fn subscribe() -> watch::Receiver<()> {
    CHANGED.subscribe()
}

/// Sets the global tracing subscriber. The console shows `level` and up, as RUST_LOG says otherwise, like
/// `dioxus::logger::init`. The buffer keeps the same, plus every level from the GUI's own crates.
#[expect(clippy::expect_used, reason = "the directives are constants that parse")]
pub fn init(level: Level) -> Result<(), SetGlobalDefaultError> {
    let base_filter = || EnvFilter::builder()
        .with_default_directive(level.into())
        .from_env_lossy()
        // hyper has `debug!` sitting around in some places that are spammy
        .add_directive("hyper_util=warn".parse().expect("valid directive"));

    // Under `dx serve`, dx adds its own time and target
    let console: Box<dyn Layer<Registry> + Send + Sync> = if dioxus_cli_config::is_cli_enabled() {
        fmt::layer().without_time().with_target(false).boxed()
    } else {
        fmt::layer().boxed()
    };

    let buffer_filter = BUFFER_DIRECTIVES.into_iter()
        .fold(base_filter(), |filter, directive| filter.add_directive(directive.parse().expect("valid directive")));

    let subscriber = Registry::default()
        .with(console.with_filter(base_filter()))
        .with(BufferLayer.with_filter(buffer_filter));
    set_global_default(subscriber)
}

/// Copies every event it's given into [`BUFFER`].
struct BufferLayer;

impl<S: Subscriber> Layer<S> for BufferLayer {
    fn on_event(&self, event: &Event<'_>, _ctx: Context<'_, S>) {
        let metadata = event.metadata();
        let mut visitor = MessageVisitor::default();
        event.record(&mut visitor);
        let mut message = visitor.message;
        message.push_str(&visitor.fields);

        // Made before the lock is taken, to hold it as briefly as can be
        let time = ZonedDateTime::now();
        let target = metadata.target().to_owned();
        let level = *metadata.level();
        {
            let mut buffer = buffer();
            let id = buffer.next_id;
            buffer.next_id += 1;
            if buffer.lines.len() >= CAPACITY {
                buffer.lines.pop_front();
            }
            buffer.lines.push_back(Arc::new(LogLine { id, time, level, target, message }));
        }
        CHANGED.send_replace(());
    }
}

/// Writes fields as the console's formatter does: the message as is, then the rest as ` name=value`.
#[derive(Default)]
struct MessageVisitor {
    message: String,
    fields: String,
}

impl Visit for MessageVisitor {
    fn record_str(&mut self, field: &Field, value: &str) {
        if field.name() == "message" {
            self.message.push_str(value);
        } else {
            self.record_debug(field, &value);
        }
    }

    #[expect(clippy::let_underscore_must_use, reason = "writing to a String can't fail")]
    fn record_debug(&mut self, field: &Field, value: &dyn Debug) {
        match field.name() {
            "message" => { let _ = write!(self.message, "{value:?}"); },
            // Metadata from events bridged from the `log` crate, which the console leaves out too
            name if name.starts_with("log.") => {},
            name => { let _ = write!(self.fields, " {name}={value:?}"); },
        }
    }
}

#[cfg(test)]
#[path = "../../test/gui/unit/logs.rs"]
mod tests;
