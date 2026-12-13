//! gpui-shell writes `console.log()` and errors from clicks to `tracing`, which
//! drops them unless something is listening. This keeps them until the mod
//! runtime collects them.

use futures::channel::mpsc::{UnboundedReceiver, UnboundedSender, unbounded};
use gpui_shell::Capabilities;
use std::{
    cell::RefCell,
    fmt::{self, Write as _},
};
use tracing::{
    Event, Level, Metadata, Subscriber,
    field::{Field, Visit},
    span,
};

pub(super) struct Message {
    pub level: Level,
    /// Whether a mod wrote it with `console`, rather than gpui-shell.
    pub is_from_console: bool,
    pub text: String,
    /// What the code that was running may do, which tells whose code it was.
    pub capabilities: Capabilities,
}

thread_local! {
    // Mods run on one thread. In tests, each has a thread of its own.
    static MESSAGES: RefCell<Vec<Message>> = const { RefCell::new(Vec::new()) };
    static WAKE: RefCell<Option<UnboundedSender<()>>> = const { RefCell::new(None) };
}

/// Starts keeping messages from mods on this thread. Something arrives each time
/// there is one to collect.
pub(super) fn listen() -> UnboundedReceiver<()> {
    // Fails only if something is already listening, such as this.
    tracing::subscriber::set_global_default(MessageKeeper).ok();
    let (sender, receiver) = unbounded();
    WAKE.set(Some(sender));
    receiver
}

pub(super) fn take_messages() -> Vec<Message> {
    MESSAGES.take()
}

/// Adds a failure that gpui-shell doesn't know about. `capabilities` tell whose it
/// is.
pub(super) fn add_failure(text: String, capabilities: Capabilities) {
    keep(Message {
        level: Level::ERROR,
        is_from_console: false,
        text,
        capabilities,
    });
}

/// Runs `draw`, and makes everything it says belong to the mod that may do this.
/// gpui-shell turns what a mod described into elements after the mod's code has run, so
/// it doesn't know whose they are.
pub(super) fn keep_as_messages_of<Output>(
    capabilities: &Capabilities,
    draw: impl FnOnce() -> Output,
) -> Output {
    let already_there = MESSAGES.with_borrow(Vec::len);
    let output = draw();
    MESSAGES.with_borrow_mut(|messages| {
        for message in messages.iter_mut().skip(already_there) {
            message.capabilities = capabilities.clone();
        }
    });
    output
}

fn keep(message: Message) {
    MESSAGES.with_borrow_mut(|messages| messages.push(message));
    WAKE.with_borrow(|wake| {
        if let Some(wake) = wake {
            wake.unbounded_send(()).ok();
        }
    });
}

struct MessageKeeper;

impl Subscriber for MessageKeeper {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.is_event()
            && metadata.target().starts_with("gpui_shell")
            && *metadata.level() <= Level::INFO
    }

    fn event(&self, event: &Event<'_>) {
        let mut text = MessageText(String::new());
        event.record(&mut text);
        keep(Message {
            level: *event.metadata().level(),
            is_from_console: event.metadata().target() == "gpui_shell::script",
            text: text.0,
            capabilities: gpui_shell::current_capabilities(),
        });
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
