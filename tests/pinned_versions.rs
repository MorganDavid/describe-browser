//! Checks that GPUI, `NativeView` and gpui-shell build against one GPUI.
//! If a version bump pulls in a second copy, this file stops compiling.

use gpui::{App, NativeView, Window};
use gpui_shell::ShellRuntime;
use std::{ffi::c_void, ptr::NonNull, rc::Rc};

#[test]
fn gpui_native_view_and_gpui_shell_share_one_gpui() {
    let _: unsafe fn(NonNull<c_void>, &mut Window, &mut App) -> gpui::Result<NativeView> =
        NativeView::new;
    let _: fn(&mut App) = gpui_shell::init;
    let _: fn(&mut App) -> gpui::Result<Rc<ShellRuntime>> = ShellRuntime::new;
}
