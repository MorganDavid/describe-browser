//! The window: a mod on the left, the page that is showing, and a temporary
//! menu.
//!
//! The menu and the shortcuts are only for testing the core. Mods replace them
//! in stage 7. In stage 5 this grows into the Layout box, which reads where
//! things go from a file. See docs/05-ui.md.

use crate::{browser::Browser, reactivity::when_something_changes, tabs::TabId};
use anyhow::Result;
use gpui::{
    Action, AnyView, App, Context, Entity, KeyBinding, MouseButton, MouseDownEvent, NativeView,
    Pixels, Point, Render, Subscription, Window, actions, anchored, deferred, div, prelude::*, px,
    rgb,
};
use gpui_base::input::{Escape, Input, InputEvent, InputState};

const PANEL_WIDTH: Pixels = px(240.);
/// Wider than the panel, so the menu always overlaps the page.
const MENU_WIDTH: Pixels = px(320.);
const START_URL: &str = "https://duckduckgo.com/";
const HELP: [&str; 6] = [
    "Cmd+T: new tab",
    "Cmd+W: close tab",
    "Ctrl+Tab, Ctrl+Shift+Tab: switch",
    "Cmd+[, Cmd+]: back, forward",
    "Cmd+R: reload",
    "Right-click here: go to an address",
];

actions!(
    change_browse,
    [
        NewTab,
        CloseTab,
        NextTab,
        PreviousTab,
        Back,
        Forward,
        Reload
    ]
);

pub fn init(cx: &mut App) {
    cx.bind_keys([
        KeyBinding::new("cmd-t", NewTab, None),
        KeyBinding::new("cmd-w", CloseTab, None),
        KeyBinding::new("ctrl-tab", NextTab, None),
        KeyBinding::new("ctrl-shift-tab", PreviousTab, None),
        KeyBinding::new("cmd-[", Back, None),
        KeyBinding::new("cmd-]", Forward, None),
        KeyBinding::new("cmd-r", Reload, None),
    ]);
    when_something_changes(|_, cx| cx.refresh_windows(), cx);
}

/// For [`Browser::new`]. Pages see keys first, so without this a page could keep
/// our shortcuts.
pub fn reserve_shortcuts(view: &NativeView) {
    view.reserve_action::<NewTab>();
    view.reserve_action::<CloseTab>();
    view.reserve_action::<NextTab>();
    view.reserve_action::<PreviousTab>();
    view.reserve_action::<Back>();
    view.reserve_action::<Forward>();
    view.reserve_action::<Reload>();
}

pub struct BrowserWindow {
    browser: Entity<Browser>,
    left_mod: AnyView,
    menu: Option<OpenMenu>,
}

struct OpenMenu {
    position: Point<Pixels>,
    field: Entity<InputState>,
    _submit: Subscription,
}

impl BrowserWindow {
    /// Opens the first tab too.
    pub fn new(
        browser: Entity<Browser>,
        left_mod: AnyView,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let mut this = Self {
            browser,
            left_mod,
            menu: None,
        };
        this.open_tab(window, cx);
        this
    }

    fn open_tab(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        self.browser.update(cx, |browser, cx| {
            report(browser.open(START_URL, window, cx))
        });
    }

    /// Shows the tab `step` places after this one, in the order they opened.
    fn switch_tab(&mut self, step: isize, window: &mut Window, cx: &mut Context<Self>) {
        self.browser.update(cx, |browser, cx| {
            let tabs = browser.read_tab_store().tabs();
            let shown = browser.read_tab_store().shown();
            let Some(index) = tabs.iter().position(|tab| Some(tab.id) == shown) else {
                return;
            };
            let next = (index as isize + step).rem_euclid(tabs.len() as isize);
            let next = tabs[next as usize].id;
            browser.show(next, window, cx);
        });
    }

    /// Handles a shortcut that acts on the tab that is showing.
    fn on_shown_tab<A: Action>(
        cx: &mut Context<Self>,
        act: impl Fn(&mut Browser, TabId, &mut Window, &mut Context<Browser>) + 'static,
    ) -> impl Fn(&A, &mut Window, &mut App) + 'static {
        cx.listener(move |this, _: &A, window, cx| {
            this.close_menu(window, cx);
            this.browser.update(cx, |browser, cx| {
                if let Some(tab) = browser.read_tab_store().shown() {
                    act(browser, tab, window, cx);
                }
            });
        })
    }

    fn open_menu(&mut self, event: &MouseDownEvent, window: &mut Window, cx: &mut Context<Self>) {
        let field = cx.new(|cx| InputState::new(window, cx).placeholder("Address, then Enter"));
        field.update(cx, |field, cx| field.focus(window, cx));
        let submit = cx.subscribe_in(&field, window, |this, field, event, window, cx| {
            if let InputEvent::PressEnter { .. } = event {
                let address = field.read(cx).value().to_string();
                this.close_menu(window, cx);
                this.go_to(&address, cx);
            }
        });
        self.menu = Some(OpenMenu {
            position: event.position,
            field,
            _submit: submit,
        });
        cx.notify();
    }

    fn close_menu(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if self.menu.take().is_none() {
            return;
        }
        let focus = self
            .browser
            .update(cx, |browser, cx| browser.focus_handle(cx));
        window.focus(&focus, cx);
        cx.notify();
    }

    fn go_to(&mut self, address: &str, cx: &mut Context<Self>) {
        let address = address.trim();
        if address.is_empty() {
            return;
        }
        let url = if address.contains("://") {
            address.to_string()
        } else {
            format!("https://{address}")
        };
        let browser = self.browser.read(cx);
        if let Some(tab) = browser.read_tab_store().shown() {
            report(browser.navigate(tab, &url));
        }
    }

    fn render_menu(&self, menu: &OpenMenu, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        let content = div()
            .id("menu")
            .debug_selector(|| "menu".into())
            // Without this, clicks on the menu would also reach the page.
            .occlude()
            .on_mouse_down_out(cx.listener(|this, _, window, cx| this.close_menu(window, cx)))
            .on_action(cx.listener(|this, _: &Escape, window, cx| this.close_menu(window, cx)))
            .w(MENU_WIDTH)
            .p_2()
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
            );
        deferred(
            anchored()
                .position(menu.position)
                .snap_to_window_with_margin(px(8.))
                .child(content),
        )
    }

    fn render_panel(&self, cx: &mut Context<Self>) -> impl IntoElement + use<> {
        div()
            .id("panel")
            .flex_none()
            .w(PANEL_WIDTH)
            .h_full()
            .flex()
            .flex_col()
            .bg(rgb(0xf4f4f5))
            .on_mouse_down(MouseButton::Right, cx.listener(Self::open_menu))
            .child(div().flex_1().min_h_0().child(self.left_mod.clone()))
            .child(
                div()
                    .flex_none()
                    .p_4()
                    .text_xs()
                    .text_color(rgb(0x71717a))
                    .children(HELP),
            )
    }
}

impl Render for BrowserWindow {
    fn render(&mut self, _window: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let menu = self.menu.as_ref().map(|menu| self.render_menu(menu, cx));
        let panel = self.render_panel(cx);
        let browser = self.browser.read(cx);
        let page = browser.shown_view();
        let empty_focus = browser.empty_focus().clone();
        div()
            .size_full()
            .flex()
            .text_sm()
            .text_color(rgb(0x18181b))
            .on_action(cx.listener(|this, _: &NewTab, window, cx| {
                this.close_menu(window, cx);
                this.open_tab(window, cx);
            }))
            .on_action(cx.listener(|this, _: &NextTab, window, cx| {
                this.close_menu(window, cx);
                this.switch_tab(1, window, cx);
            }))
            .on_action(cx.listener(|this, _: &PreviousTab, window, cx| {
                this.close_menu(window, cx);
                this.switch_tab(-1, window, cx);
            }))
            .on_action(Self::on_shown_tab::<CloseTab>(cx, Browser::close))
            .on_action(Self::on_shown_tab::<Back>(cx, |browser, tab, _, _| {
                browser.back(tab)
            }))
            .on_action(Self::on_shown_tab::<Forward>(cx, |browser, tab, _, _| {
                browser.forward(tab)
            }))
            .on_action(Self::on_shown_tab::<Reload>(cx, |browser, tab, _, _| {
                report(browser.reload(tab))
            }))
            .child(panel)
            .child(div().flex_1().min_w_0().h_full().map(|area| match page {
                Some(page) => area.child(page),
                None => area.track_focus(&empty_focus).p_4().child("No tab open"),
            }))
            .children(menu)
    }
}

fn report(result: Result<()>) {
    if let Err(error) = result {
        eprintln!("{error:#}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{browser::PageEvent, fake_web_engine::FakeWeb};
    use gpui::{Focusable, Modifiers, TestAppContext, VisualTestContext, point};

    const IN_PANEL: Point<Pixels> = point(px(100.), px(100.));
    const ON_PAGE: Point<Pixels> = point(px(700.), px(400.));

    fn open(cx: &mut TestAppContext) -> (Entity<BrowserWindow>, FakeWeb, &mut VisualTestContext) {
        cx.update(|cx| {
            gpui_shell::init(cx);
            init(cx);
        });
        let (web, events) = FakeWeb::new();
        let engine = Box::new(web.clone());
        let (view, cx) = cx.add_window_view(|window, cx| {
            let browser = cx.new(|cx| Browser::new(engine, events, reserve_shortcuts, window, cx));
            let left_mod = cx.new(|_| RedrawCounter(0)).into();
            BrowserWindow::new(browser, left_mod, window, cx)
        });
        cx.run_until_parked();
        (view, web, cx)
    }

    fn tab_ids(view: &Entity<BrowserWindow>, cx: &mut VisualTestContext) -> Vec<TabId> {
        view.read_with(cx, |view, cx| {
            let tabs = view.browser.read(cx).read_tab_store().tabs();
            tabs.iter().map(|tab| tab.id).collect()
        })
    }

    fn shown(view: &Entity<BrowserWindow>, cx: &mut VisualTestContext) -> Option<TabId> {
        view.read_with(cx, |view, cx| {
            view.browser.read(cx).read_tab_store().shown()
        })
    }

    fn right_click(at: Point<Pixels>, cx: &mut VisualTestContext) {
        cx.simulate_mouse_down(at, MouseButton::Right, Modifiers::default());
        cx.simulate_mouse_up(at, MouseButton::Right, Modifiers::default());
    }

    fn menu_is_open(view: &Entity<BrowserWindow>, cx: &mut VisualTestContext) -> bool {
        view.read_with(cx, |view, _| view.menu.is_some())
    }

    fn page_is_focused(view: &Entity<BrowserWindow>, cx: &mut VisualTestContext) -> bool {
        view.update_in(cx, |view, window, cx| {
            let page = view.browser.read(cx).shown_view();
            page.is_some_and(|page| page.focus_handle(cx).is_focused(window))
        })
    }

    /// Draws nothing, but counts how often it is asked to.
    struct RedrawCounter(usize);

    impl Render for RedrawCounter {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            self.0 += 1;
            div()
        }
    }

    #[gpui::test]
    fn clicking_the_menu_over_the_page_keeps_it_open(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        right_click(IN_PANEL, cx);
        let menu = cx.debug_bounds("menu").unwrap();
        assert!(
            menu.right() > PANEL_WIDTH,
            "the menu should overlap the page"
        );

        cx.simulate_click(
            point(menu.right() - px(10.), menu.center().y),
            Modifiers::default(),
        );
        assert!(menu_is_open(&view, cx));
    }

    #[gpui::test]
    fn typing_goes_to_the_menu_then_back_to_the_page(cx: &mut TestAppContext) {
        let (view, _, cx) = open(cx);
        assert!(page_is_focused(&view, cx));

        // Opening the menu again while it is open must not lose the page.
        right_click(IN_PANEL, cx);
        right_click(point(px(20.), px(400.)), cx);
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
        let (view, _, cx) = open(cx);
        for outside in [ON_PAGE, point(px(20.), px(400.))] {
            right_click(IN_PANEL, cx);
            assert!(menu_is_open(&view, cx));
            cx.simulate_click(outside, Modifiers::default());
            assert!(!menu_is_open(&view, cx));
            assert!(page_is_focused(&view, cx));
        }
    }

    #[gpui::test]
    fn an_address_typed_in_the_menu_loads_in_the_shown_tab(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        right_click(IN_PANEL, cx);
        cx.simulate_input("apple.com");
        cx.simulate_keystrokes("enter");
        assert!(!menu_is_open(&view, cx));
        let tab = shown(&view, cx).unwrap();
        assert_eq!(web.calls(tab).last().unwrap(), "load https://apple.com");
    }

    #[gpui::test]
    fn switching_tabs_keeps_every_page_and_loads_nothing(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        cx.simulate_keystrokes("cmd-t cmd-t");
        let tabs = tab_ids(&view, cx);
        assert_eq!(tabs.len(), 3);
        assert_eq!(shown(&view, cx), Some(tabs[2]));

        for (keys, expected) in [
            ("ctrl-tab", tabs[0]),
            ("ctrl-tab", tabs[1]),
            ("ctrl-shift-tab", tabs[0]),
            ("ctrl-shift-tab", tabs[2]),
        ] {
            cx.simulate_keystrokes(keys);
            assert_eq!(shown(&view, cx), Some(expected));
            assert!(page_is_focused(&view, cx));
        }
        for tab in tabs {
            assert_eq!(web.calls(tab), [format!("load {START_URL}")]);
        }
    }

    #[gpui::test]
    fn closing_a_tab_shows_the_most_recently_viewed_one(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        cx.simulate_keystrokes("cmd-t cmd-t");
        let tabs = tab_ids(&view, cx);
        cx.simulate_keystrokes("ctrl-tab"); // Viewed in the order 1, 2, 3, 1.

        cx.simulate_keystrokes("cmd-w");
        assert_eq!(shown(&view, cx), Some(tabs[2]));
        assert!(page_is_focused(&view, cx));
        assert!(!web.is_open(tabs[0]));
    }

    #[gpui::test]
    fn shortcuts_still_work_after_the_last_tab_closes(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let tab = shown(&view, cx).unwrap();
        cx.simulate_keystrokes("cmd-w");
        assert_eq!(shown(&view, cx), None);
        assert!(!web.is_open(tab));

        // With nothing open, these do nothing.
        cx.simulate_keystrokes("cmd-w cmd-r ctrl-tab");
        cx.simulate_keystrokes("cmd-t");
        assert_eq!(tab_ids(&view, cx).len(), 1);
        assert!(page_is_focused(&view, cx));
    }

    #[gpui::test]
    fn shortcuts_reach_the_shown_page_even_from_the_menu(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let tab = shown(&view, cx).unwrap();
        cx.simulate_keystrokes("cmd-[ cmd-]");
        right_click(IN_PANEL, cx);
        cx.simulate_keystrokes("cmd-r");
        assert!(!menu_is_open(&view, cx));
        assert_eq!(web.calls(tab)[1..], ["back", "forward", "reload"]);
    }

    #[gpui::test]
    fn a_new_window_opens_as_a_tab_and_can_close_itself(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let opener = shown(&view, cx);
        let tab = TabId::new();
        let opened = PageEvent::Opened {
            tab,
            url: "https://example.com/".into(),
            page: web.page(tab),
        };
        web.send(opened, cx);
        assert_eq!(shown(&view, cx), Some(tab));
        // WebKit loads the address itself, so loading it here would be twice.
        assert!(web.calls(tab).is_empty());

        web.send(PageEvent::Closed(tab), cx);
        assert_eq!(shown(&view, cx), opener);
    }

    #[gpui::test]
    fn only_a_real_change_redraws(cx: &mut TestAppContext) {
        let (view, web, cx) = open(cx);
        let tab = shown(&view, cx).unwrap();
        // Any change redraws every window, so another one can do the counting.
        let counter = cx.add_window(|_, _| RedrawCounter(0));
        cx.run_until_parked();
        let redraws =
            |cx: &mut VisualTestContext| counter.read_with(cx, |counter, _| counter.0).unwrap();

        let before = redraws(cx);
        web.set_title(tab, "Title", cx);
        assert_eq!(redraws(cx), before + 1);
        web.set_title(tab, "Title", cx);
        assert_eq!(redraws(cx), before + 1);
    }
}
