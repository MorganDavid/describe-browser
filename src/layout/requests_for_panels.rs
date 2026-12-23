//! Showing, hiding and resizing panels while the browser runs. Like dragging, this lasts
//! until the layout is read from its file again.

use super::{WindowLayout, layout_file::LayoutTree};
use crate::reactivity::{Key, publish, read};
use anyhow::{Context as _, Result, bail};
use gpui::{Context, FocusHandle, IntoElement, Pixels, Size, Styled, Window, canvas, px};

/// A copy of what the layout knows about one panel.
#[derive(Clone, Debug, PartialEq)]
pub struct PanelFacts {
    pub id: String,
    pub mod_id: String,
    /// Whether it is on screen. Not if something around it is hidden.
    pub is_shown: bool,
    /// How long it is along its row or column. `None` if it shares what is left.
    pub size: Option<Pixels>,
    /// How large it is, if it is drawn over the rest of the window.
    pub floating: Option<Size<Pixels>>,
}

/// A panel that gets the keyboard as soon as it has been drawn.
pub(super) struct NextKeyboardOwner {
    pub panel_id: String,
    /// The panel itself has the keyboard for one moment, so that "the next field" is the
    /// first one in it.
    pub focus: FocusHandle,
}

impl WindowLayout {
    /// Every panel, in the order of the file.
    pub fn read_panels(&self) -> Vec<PanelFacts> {
        read(Key::Panels);
        let panels = self.tree.panels_with_entries();
        let panels = panels.map(|(index, panel)| {
            let entry = &self.tree.entries[index];
            let path = self.tree.path_to(index);
            PanelFacts {
                id: panel.id.clone(),
                mod_id: panel.mod_id.clone(),
                is_shown: !path.iter().any(|&index| self.tree.entries[index].hidden),
                size: entry.size,
                floating: entry.floating,
            }
        });
        panels.collect()
    }

    /// With `gives_keyboard`, the first text field in it gets the keyboard.
    pub fn show_panel(
        &mut self,
        id: &str,
        gives_keyboard: bool,
        cx: &mut Context<Self>,
    ) -> Result<()> {
        let panel = self.tree.find_panel(id)?;
        let mut has_changed = false;
        // Also what is around it, or it still couldn't be seen.
        for index in self.tree.path_to(panel) {
            has_changed |= std::mem::take(&mut self.tree.entries[index].hidden);
        }
        if gives_keyboard {
            self.next_keyboard_owner = Some(NextKeyboardOwner {
                panel_id: id.into(),
                focus: cx.focus_handle(),
            });
            cx.notify();
        }
        if has_changed {
            self.tell_that_panels_changed(cx);
        }
        Ok(())
    }

    /// Its mod goes on running. If it had the keyboard, the page gets it.
    pub fn hide_panel(&mut self, id: &str, cx: &mut Context<Self>) -> Result<()> {
        let panel = self.tree.find_panel(id)?;
        if self
            .next_keyboard_owner
            .as_ref()
            .is_some_and(|next| next.panel_id == id)
        {
            self.next_keyboard_owner = None;
        }
        if !std::mem::replace(&mut self.tree.entries[panel].hidden, true) {
            self.tell_that_panels_changed(cx);
        }
        Ok(())
    }

    /// Within the limits that the file has for it.
    pub fn resize_panel(&mut self, id: &str, size: Pixels, cx: &mut Context<Self>) -> Result<()> {
        let panel = self.tree.find_panel(id)?;
        let entry = &mut self.tree.entries[panel];
        if entry.floating.is_some() {
            bail!("the panel \"{id}\" is floating, so only layout.json says how large it is");
        }
        let size = size.min(entry.max.unwrap_or(Pixels::MAX));
        let size = size.max(entry.min.unwrap_or(px(0.)));
        if entry.size != Some(size) {
            entry.size = Some(size);
            self.tell_that_panels_changed(cx);
        }
        Ok(())
    }

    pub(super) fn tell_that_panels_changed(&mut self, cx: &mut Context<Self>) {
        // A line that is being dragged may be between other panels now.
        self.line_drag = None;
        cx.notify();
        publish(Key::Panels, cx);
    }

    /// Put this in the panel that gets the keyboard. Only what is on screen can have it, so
    /// it waits until this frame is.
    pub(super) fn render_handing_over_keyboard(
        &self,
        next: &NextKeyboardOwner,
        cx: &mut Context<Self>,
    ) -> impl IntoElement + use<> {
        let (layout, focus) = (cx.weak_entity(), next.focus.clone());
        let hand_over = move |window: &mut Window, cx: &mut gpui::App| {
            let was_given = layout.update(cx, |this, _| {
                let next = this.next_keyboard_owner.take();
                next.is_some_and(|next| next.focus == focus)
            });
            if !was_given.unwrap_or(false) {
                return;
            }
            let had_keyboard = window.focused(cx);
            window.focus(&focus, cx);
            window.focus_next(cx);
            let field = window.focused(cx);
            if !field.is_some_and(|field| focus.contains(&field, window) && field != focus)
                && let Some(had_keyboard) = had_keyboard
            {
                // It has no field, and this would have chosen one elsewhere.
                window.focus(&had_keyboard, cx);
            }
        };
        canvas(
            |_, _, _| {},
            move |_, _, window, cx| window.defer(cx, hand_over),
        )
        .absolute()
        .size_0()
    }
}

impl LayoutTree {
    fn find_panel(&self, id: &str) -> Result<usize> {
        let mut panels = self.panels_with_entries();
        let found = panels.find(|(_, panel)| panel.id == id);
        found.map(|(index, _)| index).with_context(|| {
            let ids: Vec<_> = self.panels().map(|panel| panel.id.as_str()).collect();
            format!(
                "layout.json has no panel \"{id}\". It has: {}",
                ids.join(", ")
            )
        })
    }
}
