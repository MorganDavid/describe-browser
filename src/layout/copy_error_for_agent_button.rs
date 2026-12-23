//! The button beside an error in the window. It copies what the user's agent needs to fix it,
//! which the problem list writes, and says "Copied" for a moment.

use crate::problem_list::ProblemList;
use gpui::{ClipboardItem, ElementId, Entity, SharedString, div, prelude::*, rgb};
use std::time::Duration;

const HOW_LONG_IT_SAYS_COPIED: Duration = Duration::from_secs(2);

#[derive(IntoElement)]
pub struct CopyErrorForAgentButton {
    pub problems: Entity<ProblemList>,
    /// The text of the error beside it.
    pub shown_error: SharedString,
    /// Of the error, so that each button has its own.
    pub name: &'static str,
}

impl RenderOnce for CopyErrorForAgentButton {
    fn render(self, window: &mut gpui::Window, cx: &mut gpui::App) -> impl IntoElement {
        let Self {
            problems,
            shown_error,
            name,
        } = self;
        let id = format!("copy {name} for agent");
        let has_just_copied = window.use_keyed_state(
            ElementId::Name(format!("{id}: has just copied").into()),
            cx,
            |_, _| false,
        );
        let label = match *has_just_copied.read(cx) {
            true => "Copied",
            false => "Copy for agent",
        };
        div()
            .id(SharedString::from(id.clone()))
            .debug_selector(|| id)
            .flex_none()
            .px_1p5()
            .rounded_sm()
            .border_1()
            .border_color(rgb(0xfca5a5))
            .bg(rgb(0xfef2f2))
            .hover(|button| button.bg(rgb(0xfecaca)))
            .cursor_pointer()
            .whitespace_nowrap()
            .child(label)
            .on_click(move |_, _, cx| {
                let text = problems.read(cx).write_text_for_agent(&shown_error);
                cx.write_to_clipboard(ClipboardItem::new_string(text));
                say_copied_for_a_moment(&has_just_copied, cx);
            })
    }
}

fn say_copied_for_a_moment(has_just_copied: &Entity<bool>, cx: &mut gpui::App) {
    has_just_copied.update(cx, |has_just_copied, cx| {
        *has_just_copied = true;
        cx.notify();
    });
    let has_just_copied = has_just_copied.downgrade();
    cx.spawn(async move |cx| {
        cx.background_executor()
            .timer(HOW_LONG_IT_SAYS_COPIED)
            .await;
        has_just_copied.update(cx, |has_just_copied, cx| {
            *has_just_copied = false;
            cx.notify();
        })
    })
    .detach();
}
