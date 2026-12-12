//! How a change reaches the screen. Every read of shared data goes through
//! [`read`] and every change through [`publish`], each with a precise key.
//!
//! For now the keys are ignored and any change redraws everything. Redrawing
//! only what read the key later means changing these two functions and nothing
//! else. See docs/09-reactivity.md.

use crate::tabs::TabId;
use gpui::App;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Key {
    /// Changes when a tab opens, closes or changes in any way.
    Tabs,
    /// Changes when this tab does.
    Tab(TabId),
    /// Changes when a different tab is showing.
    ShownTab,
}

/// Notes that whatever is being drawn depends on `key`.
pub fn read(_key: Key) {}

/// Says that `key` changed. Call it only if something really did. Many calls
/// before the next frame cause one redraw.
pub fn publish(_key: Key, cx: &mut App) {
    cx.refresh_windows();
}
