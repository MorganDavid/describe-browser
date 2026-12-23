//! The window: an empty left panel, the page, and a temporary menu.
//!
//! The menu only exists to prove that GPUI can draw over a page and that
//! clicks and typing go to the right place. A mod replaces it in stage 7.

use gpui::{
    App, Context, Entity, FocusHandle, Focusable, KeyBinding, MouseButton, MouseDownEvent,
    NativeView, Pixels, Point, Render, Window, actions, anchored, deferred, div, prelude::*, px,
    rgb,
};
use gpui_base::input::{Escape, Input, InputState};

const PANEL_WIDTH: Pixels = px(240.);
/// Wider than the panel, so the menu always overlaps the page.
const MENU_WIDTH: Pixels = px(320.);

actions!(change_browse, [TestShortcut]);

pub fn init(cx: &mut App) {
    cx.bind_keys([KeyBinding::new("cmd-t", TestShortcut, None)]);
}

pub struct BrowserWindow {
    page: NativeView,
    menu: Option<OpenMenu>,
    menu_clicks: usize,
    shortcut_presses: usize,
}

struct OpenMenu {
    position: Point<Pixels>,
    field: Entity<InputState>,
    previous_focus: Option<FocusHandle>,
}

impl BrowserWindow {
    pub fn new(page: NativeView, window: &mut Window, cx: &mut Context<Self>) -> Self {
        // Pages see keys first, so without this a page could keep the shortcut.
        page.reserve_action::<TestShortcut>();
        window.focus(&page.focus_handle(cx), cx);
        Self {
            page,
            menu: None,
            menu_clicks: 0,
            shortcut_presses: 0,
        }
    }

    fn open_menu(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let previous_focus = window.focused(cx);
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Type here"));
        field.update(cx, |field, cx| field.focus(window, cx));
        self.menu = Some(OpenMenu {
            position: event.position,
            field,
            previous_focus,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let Some(menu) = self.menu.take() else {
            return;
        };
        if let Some(focus) = menu.previous_focus {
            window.focus(&focus, cx);
        }
        cx.notify();
    }

    fn render_menu(&self, menu: &OpenMenu, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let content = div()
            .id("menu")
            // Without this, clicks on the menu would also reach the page.
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close_menu(window, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.close_menu(window, cx)))
            .w(MENU_WIDTH)
            .p_2()
            .flex()
            .flex_col()
            .gap_2()
            .rounded_lg()
            .border_1()
            .border_color(rgb(0xd4d4d8))
            .bg(rgb(0xffffff))
            .shadow_lg()
            .child(
                div()
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .border_1()
                    .border_color(rgb(0xa1a1aa))
                    .child(Input::new(&menu.field)),
            )
            .child(
                div()
                    .id("menu-item")
                    .debug_selector(|| "menu-item".into())
                    .px_2()
                    .py_1()
                    .rounded_md()
                    .hover(|style| style.bg(rgb(0xe4e4e7)))
                    .child(format!("Clicked {} times", self.menu_clicks))
                    .on_click(cx.listener(|this, _, _, cx| {
                        this.menu_clicks += 1;
                        cx.notify();
                    })),
            );
        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(8.))
                .child(content),
        )
    }
}

impl Render for BrowserWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.as_ref().map(|menu| self.render_menu(menu, cx));
        div()
            .size_full()
            .flex()
            .text_sm()
            .text_color(rgb(0x18181b))
            .on_action(cx.listener(|this, _: &TestShortcut, _, cx| {
                this.shortcut_presses += 1;
                cx.notify();
            }))
            .child(
                div()
                    .id("panel")
                    .flex_none()
                    .w(PANEL_WIDTH)
                    .h_full()
                    .p_4()
                    .bg(rgb(0xf4f4f5))
                    .on_mouse_down(MouseButton::Right, cx.listener(Self::open_menu))
                    .child("Right-click here for the test menu.")
                    .child(format!("Cmd+T pressed {} times", self.shortcut_presses)),
            )
            .child(div().flex_1().min_w_0().h_full().child(self.page.clone()))
            .children(menu)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use gpui::{Modifiers, TestAppContext, VisualTestContext, point};
    use std::ptr::NonNull;

    const IN_PANEL: Point<Pixels> = point(px(100.), px(100.));
    const ON_PAGE: Point<Pixels> = point(px(700.), px(400.));

    fn open(cx: &mut TestAppContext) -> (Entity<BrowserWindow>, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_shell::init(cx);
            init(cx);
        });
        let (view, cx) = cx.add_window_view(|window, cx| {
            // SAFETY: Test windows never read the pointer.
            let page = unsafe { NativeView::new(NonNull::dangling(), window, cx) }.unwrap();
            BrowserWindow::new(page, window, cx)
        });
        cx.run_until_parked();
        (view, cx)
    }

    fn right_click_panel(cx: &mut VisualTestContext) {
        cx.simulate_mouse_down(IN_PANEL, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(IN_PANEL, MouseButton::Right, Modifiers::default());
    }

    fn menu_is_open(view: &Entity<BrowserWindow>, cx: &mut VisualTestContext) -> bool {
        view.read_with(cx, |view, _| view.menu.is_some())
    }

    fn page_is_focused(view: &Entity<BrowserWindow>, cx: &mut VisualTestContext) -> bool {
        view.update_in(cx, |view, window, cx| {
            view.page.focus_handle(cx).is_focused(window)
        })
    }

    #[gpui::test]
    fn clicking_a_menu_item_keeps_the_menu_open(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        right_click_panel(cx);
        let item = cx.debug_bounds("menu-item").unwrap();
        assert!(
            item.right() > PANEL_WIDTH,
            "the menu should overlap the page"
        );

        cx.simulate_click(
            point(item.right() - px(10.), item.center().y),
            Modifiers::default(),
        );
        assert_eq!(view.read_with(cx, |view, _| view.menu_clicks), 1);
        assert!(menu_is_open(&view, cx));
    }

    #[gpui::test]
    fn typing_goes_to_the_menu_then_back_to_the_page(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        assert!(page_is_focused(&view, cx));

        right_click_panel(cx);
        assert!(!page_is_focused(&view, cx));
        cx.simulate_input("hello");
        view.read_with(cx, |view, cx| {
            let menu = view.menu.as_ref().unwrap();
            assert_eq!(menu.field.read(cx).value(), "hello");
        });

        cx.simulate_keystrokes("escape");
        assert!(!menu_is_open(&view, cx));
        assert!(page_is_focused(&view, cx));
    }

    #[gpui::test]
    fn clicking_outside_closes_the_menu(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        for outside in [ON_PAGE, point(px(20.), px(400.))] {
            right_click_panel(cx);
            assert!(menu_is_open(&view, cx));
            cx.simulate_click(outside, Modifiers::default());
            assert!(!menu_is_open(&view, cx));
            assert!(page_is_focused(&view, cx));
        }
    }

    #[gpui::test]
    fn reopening_the_menu_still_returns_typing_to_the_page(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        right_click_panel(cx);
        cx.simulate_mouse_down(
            point(px(20.), px(400.)),
            MouseButton::Right,
            Modifiers::default(),
        );
        assert!(menu_is_open(&view, cx));

        cx.simulate_keystrokes("escape");
        assert!(!menu_is_open(&view, cx));
        assert!(page_is_focused(&view, cx));
    }

    #[gpui::test]
    fn shortcut_works_from_the_page_and_the_menu(cx: &mut TestAppContext) {
        let (view, cx) = open(cx);
        cx.simulate_keystrokes("cmd-t");
        right_click_panel(cx);
        cx.simulate_keystrokes("cmd-t");
        assert_eq!(view.read_with(cx, |view, _| view.shortcut_presses), 2);
    }
}
