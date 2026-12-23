//! gpui-shell writes `console.log()` and errors from clicks to `tracing`, which
//! drops them unless something is listening. This prints them.

use std::fmt::{self, Write as _};
use tracing::{
    Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span,
};

/// Prints what mods log, and errors outside `render()`, for as long as the app
/// runs.
pub fn print_messages_from_mods() {
    // Fails only if something is already listening.
    tracing::subscriber::set_global_default(MessagePrinter).ok();
}

struct MessagePrinter;

impl Subscriber for MessagePrinter {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_event()
            && metadata.target().starts_with("gpui_shell")
            && *metadata.level() <= Level::INFO
    }

    fn event(&self, event: &Event<'_>) {
        let mut message = MessageText(String::new());
        event.record(&mut message);
        eprintln!("mod {}: {}", event.metadata().level(), message.0);
    }

    // Only events are enabled, so there are no spans to keep.
    fn new_span(&self, _: &span::Attributes<'_>) -> span::Id {
        span::Id::from_u64(1)
    }
    fn record(&self, _: &span::Id, _: &span::Record<'_>) {}
    fn record_follows_from(&self, _: &span::Id, _: &span::Id) {}
    fn enter(&self, _: &span::Id) {}
    fn exit(&self, _: &span::Id) {}
}

struct MessageText(String);

impl Visit for MessageText {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            write!(self.0, "{value:?}").ok();
        }
    }
}
