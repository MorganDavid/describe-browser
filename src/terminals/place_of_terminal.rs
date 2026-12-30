//! What one terminal's place in the layout shows: the bar of the full page access and the sites
//! that agents in it have, and its shell, or why there is none, and how to start one again.

use super::{
    ColorsOfTerminal, RunningShell, ShellToStart, WhatStartsShells,
    start_scripts::{FolderOfStartScripts, Secret},
};
use crate::permissions::{
    FullPageAccessOfTerminal, Permissions, TerminalOfConfig, WHAT_ALLOWING_TERMINALS_MEANS,
};
use crate::tabs::TabId;
use gpui::{
    Context, Entity, FocusHandle, Hsla, IntoElement, KeyDownEvent, Keystroke, PlatformInput,
    Render, Subscription, Task, Window, div, prelude::*,
};
use std::{rc::Rc, time::Duration};

/// How often a running shell is asked whether it has ended. The library doesn't say.
const TIME_BETWEEN_LOOKS_AT_THE_SHELL: Duration = Duration::from_millis(250);

const SHELL_HAS_ENDED: &str = "The shell ended. Press Enter to start a new one.";
pub(super) const TERMINALS_ARE_OFF: &str = "Terminals are off";
pub(super) const TURN_ON_TERMINALS: &str = "Turn On Terminals";
pub(super) const NO_CONNECTIONS: &str = "No connections";
/// At the start of the bar of the sites an agent in the terminal may use.
const ICON_OF_CONNECTIONS: &str = "icons/plug.svg";
/// A minute and a bit, so that the bar is drawn just after the number has changed.
const A_LITTLE_LATER: Duration = Duration::from_millis(50);
const A_MINUTE: Duration = Duration::from_secs(60);

pub struct PlaceOfTerminal {
    /// As in `layout.json`.
    id: String,
    starts_shells: Rc<WhatStartsShells>,
    colors: ColorsOfTerminal,
    shell: StateOfShell,
    /// Of the message, so that Enter can start a new shell.
    focus: FocusHandle,
    is_shown: bool,
    /// While a shell runs.
    _watching_the_shell: Option<Task<()>>,
    permissions: Entity<Permissions>,
    _following_permissions: Subscription,
    /// While a site is allowed for a while, until the bar must show fewer minutes.
    _redrawing_the_bar: Option<Task<()>>,
}

enum StateOfShell {
    Running {
        shell: Box<dyn RunningShell>,
        secret: Secret,
    },
    Ended,
    CouldNotStart(String),
    /// Until the user allows terminals.
    NotAllowed,
}

impl PlaceOfTerminal {
    /// Starts a shell, if terminals are allowed.
    pub(super) fn new(
        id: String,
        starts_shells: Rc<WhatStartsShells>,
        colors: ColorsOfTerminal,
        permissions: Entity<Permissions>,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Self {
        let follow = |this: &mut Self, _, window: &mut Window, cx: &mut Context<Self>| {
            this.follow_permissions(window, cx)
        };
        let mut this = Self {
            id,
            starts_shells,
            colors,
            shell: StateOfShell::NotAllowed,
            focus: cx.focus_handle(),
            // Until the window draws it.
            is_shown: false,
            _watching_the_shell: None,
            _following_permissions: cx.observe_in(&permissions, window, follow),
            permissions,
            _redrawing_the_bar: None,
        };
        this.start_shell(window, cx);
        this
    }

    /// Taking the permission away ends the shell at once. Giving it starts one. The bar shows
    /// the sites as they are now.
    fn follow_permissions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        cx.notify();
        let allows = self.permissions.read(cx).allows_terminals();
        match (&self.shell, allows) {
            (StateOfShell::NotAllowed, true) => {
                let had_keyboard = self.focus.contains_focused(window, cx);
                self.start_shell(window, cx);
                if had_keyboard {
                    self.give_keyboard(window, cx);
                }
            }
            (StateOfShell::NotAllowed, false) | (_, true) => {}
            (_, false) => {
                // Dropping it hangs up.
                self.shell = StateOfShell::NotAllowed;
                self._watching_the_shell = None;
                cx.notify();
            }
        }
    }

    fn allow_terminals(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        let allowed = self.permissions.update(cx, |permissions, cx| {
            permissions.set_allows_terminals(true, cx)
        });
        // The shell has started meanwhile.
        if let Err(why) = allowed {
            tracing::warn!("{why}");
        }
        window.focus(&self.focus, cx);
        self.give_keyboard(window, cx);
    }

    /// With a new secret, and a new start script. Nothing, unless terminals are allowed.
    pub(super) fn start_shell(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        if !self.permissions.read(cx).allows_terminals() {
            self.shell = StateOfShell::NotAllowed;
            cx.notify();
            return;
        }
        self.shell = match self.start_shell_with_new_secret(window, cx) {
            Ok((shell, secret)) => {
                shell.show_or_hide(self.is_shown, cx);
                self._watching_the_shell = Some(self.watch_until_the_shell_ends(window, cx));
                StateOfShell::Running { shell, secret }
            }
            Err(why) => StateOfShell::CouldNotStart(why),
        };
        cx.notify();
    }

    fn start_shell_with_new_secret(
        &self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> Result<(Box<dyn RunningShell>, Secret), String> {
        let starts_shells = &self.starts_shells;
        let secret = Secret::make_fresh_secret_from_the_randomness_of_the_system()?;
        let script = starts_shells
            .folder_of_start_scripts
            .write_start_script(
                &secret,
                &starts_shells.setup_folder,
                &starts_shells.folder_where_shells_start,
            )?;
        let shell = ShellToStart {
            command: script.command.clone(),
            working_directory: starts_shells.folder_where_shells_start.clone(),
            colors: self.colors,
        };
        match starts_shells.engine.start_shell(shell, window, cx) {
            Ok(shell) => Ok((shell, secret)),
            Err(why) => {
                // Otherwise its secret would wait there.
                FolderOfStartScripts::delete_start_script(&script);
                Err(why)
            }
        }
    }

    fn watch_until_the_shell_ends(&self, window: &mut Window, cx: &mut Context<Self>) -> Task<()> {
        cx.spawn_in(window, async move |this, cx| {
            loop {
                cx.background_executor()
                    .timer(TIME_BETWEEN_LOOKS_AT_THE_SHELL)
                    .await;
                let has_ended = |this: &mut Self, window: &mut Window, cx: &mut Context<Self>| {
                    this.note_whether_the_shell_has_ended(window, cx)
                };
                match this.update_in(cx, has_ended) {
                    Ok(false) => {}
                    Ok(true) | Err(_) => return,
                }
            }
        })
    }

    /// Returns whether it has.
    fn note_whether_the_shell_has_ended(
        &mut self,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) -> bool {
        let StateOfShell::Running { shell, .. } = &self.shell else {
            return true;
        };
        if !shell.has_ended(cx) {
            return false;
        }
        let had_keyboard = self.focus.contains_focused(window, cx);
        self.shell = StateOfShell::Ended;
        if had_keyboard {
            window.focus(&self.focus, cx);
        }
        cx.notify();
        true
    }

    pub(super) fn is_shown(&self) -> bool {
        self.is_shown
    }

    pub(super) fn show_or_hide(&mut self, is_shown: bool, cx: &mut Context<Self>) {
        self.is_shown = is_shown;
        if let StateOfShell::Running { shell, .. } = &self.shell {
            shell.show_or_hide(is_shown, cx);
        }
    }

    pub(super) fn recolor(&mut self, colors: ColorsOfTerminal, cx: &mut Context<Self>) {
        self.colors = colors;
        if let StateOfShell::Running { shell, .. } = &self.shell
            && let Err(why) = shell.recolor(colors, cx)
        {
            tracing::warn!("couldn't recolor the terminal \"{}\": {why}", self.id);
        }
        cx.notify();
    }

    pub(super) fn give_keyboard(&mut self, window: &mut Window, cx: &mut Context<Self>) {
        match &self.shell {
            StateOfShell::Running { shell, .. } => shell.give_keyboard(window, cx),
            StateOfShell::Ended | StateOfShell::CouldNotStart(_) | StateOfShell::NotAllowed => {
                window.focus(&self.focus, cx)
            }
        }
    }

    pub(super) fn has_shell_with_secret(&self, secret: &str) -> bool {
        match &self.shell {
            StateOfShell::Running { secret: its, .. } => its.is_the_same_as(secret),
            _ => false,
        }
    }

    pub(super) fn why_the_shell_could_not_start(&self) -> Option<&str> {
        match &self.shell {
            StateOfShell::CouldNotStart(why) => Some(why),
            _ => None,
        }
    }

    /// GPUI gives Enter and Tab their text also with Shift held, and the library then sends
    /// plain Enter and Tab. So programs such as Claude Code couldn't tell Shift+Enter apart.
    /// Without the text, the library sends what Shift+Enter is. See experiment 2 in
    /// plans/39-terminals-experiment-results.md.
    fn send_shift_enter_and_shift_tab_without_their_text(
        event: &KeyDownEvent,
        window: &mut Window,
        cx: &mut Context<Self>,
    ) {
        let keystroke = &event.keystroke;
        let modifiers = keystroke.modifiers;
        let is_shift_only = modifiers.shift
            && !modifiers.control
            && !modifiers.alt
            && !modifiers.platform
            && !modifiers.function;
        let is_enter_or_tab = matches!(keystroke.key.as_str(), "enter" | "tab");
        if !is_shift_only || !is_enter_or_tab || keystroke.key_char.is_none() {
            return;
        }
        cx.stop_propagation();
        let without_text = KeyDownEvent {
            keystroke: Keystroke {
                key_char: None,
                ..keystroke.clone()
            },
            is_held: event.is_held,
            prefer_character_input: false,
        };
        // Not now, because GPUI is still giving out the first one.
        window.defer(cx, move |window, cx| {
            window.dispatch_event(PlatformInput::KeyDown(without_text), cx);
        });
    }
}

impl PlaceOfTerminal {
    fn find_terminal_of_config(&self) -> TerminalOfConfig {
        TerminalOfConfig {
            config: self.starts_shells.config.clone(),
            terminal_id: self.id.clone(),
        }
    }

    /// The cross in the bar. Only the user can press it.
    fn forbid_site(&mut self, pattern: &str, cx: &mut Context<Self>) {
        let terminal = self.find_terminal_of_config();
        let forbidden = self.permissions.update(cx, |permissions, cx| {
            permissions.forbid_site_for_terminal(&terminal, pattern, cx)
        });
        if let Err(why) = forbidden {
            tracing::warn!("{why}");
        }
    }

    /// The cross of full page access in the bar. At once.
    fn end_full_page_access(&mut self, tab: TabId, site: &str, cx: &mut Context<Self>) {
        let terminal = self.find_terminal_of_config();
        self.permissions.update(cx, |permissions, cx| {
            permissions.end_full_page_access_of_terminal(&terminal, tab, site, cx)
        });
    }

    /// Until the first one that is allowed for a while shows one minute fewer, or goes.
    fn redraw_the_bar_when_a_minute_has_passed(
        &mut self,
        times_left: impl Iterator<Item = Duration>,
        cx: &mut Context<Self>,
    ) {
        let until_a_number_changes = times_left.map(|left| {
            let into_this_minute = Duration::from_nanos((left.as_nanos() % A_MINUTE.as_nanos()) as u64);
            match into_this_minute.is_zero() {
                true => A_MINUTE,
                false => into_this_minute,
            }
        });
        self._redrawing_the_bar = until_a_number_changes.min().map(|wait| {
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait + A_LITTLE_LATER).await;
                this.update(cx, |_, cx| cx.notify()).ok();
            })
        });
    }

    /// Drawn by the browser, so that no mod can draw over it or press it. In the theme's
    /// colours, as the terminal is.
    fn render_bar_of_sites(&mut self, cx: &mut Context<Self>) -> impl IntoElement {
        let terminal = self.find_terminal_of_config();
        let sites = self.permissions.read(cx).list_sites_of_terminal(&terminal, cx);
        let full_page_access = self
            .permissions
            .read(cx)
            .list_full_page_access_of_terminal(&terminal, cx);
        let times_left = sites
            .iter()
            .filter_map(|site| site.time_left)
            .chain(full_page_access.iter().map(|access| access.time_left));
        self.redraw_the_bar_when_a_minute_has_passed(times_left, cx);
        let foreground = Hsla::from(self.colors.foreground);
        let bar = div()
            .flex_none()
            .flex()
            .flex_wrap()
            .items_center()
            .gap_1()
            .px_2()
            .py_1()
            .text_xs()
            .border_b_1()
            .border_color(foreground.opacity(0.15))
            .debug_selector(|| format!("sites of terminal {}", self.id))
            .child(
                gpui::svg()
                    .path(ICON_OF_CONNECTIONS)
                    .flex_none()
                    .size_3()
                    .text_color(foreground.opacity(0.6))
                    .debug_selector(|| format!("icon of the connections of terminal {}", self.id)),
            );
        if sites.is_empty() && full_page_access.is_empty() {
            let id = self.id.clone();
            let words = div().opacity(0.6).child(NO_CONNECTIONS);
            return bar.child(words.debug_selector(|| format!("no connections of terminal {id}")));
        }
        let id = self.id.clone();
        // The strongest first. Several tabs can be on one site, so the ID tells them apart.
        let bar = bar.children(full_page_access.into_iter().map(|access| {
            let FullPageAccessOfTerminal { tab, site, time_left } = access;
            let label = format!("Full access: {site}");
            let name = format!("full access {site}");
            let end = cx.listener(move |this, _, _, cx| this.end_full_page_access(tab, &site, cx));
            let of_tab = format!(" to tab {}", tab);
            render_entry_of_bar(&id, &name, &of_tab, label, Some(time_left), foreground, end)
        }));
        bar.children(sites.into_iter().map(|site| {
            let name = format!("site {}", site.pattern);
            let pattern = site.pattern.clone();
            let forbid = cx.listener(move |this, _, _, cx| this.forbid_site(&pattern, cx));
            render_entry_of_bar(&id, &name, "", site.pattern, site.time_left, foreground, forbid)
        }))
    }

    /// Drawn by the browser, so that no mod can draw over it or press it.
    fn render_question_whether_to_allow_terminals(
        &self,
        cx: &mut Context<Self>,
    ) -> impl IntoElement {
        let colors = self.colors;
        let button = div()
            .id("turn on terminals")
            .debug_selector(|| TURN_ON_TERMINALS.into())
            .flex_none()
            .px_3()
            .py_1()
            .rounded_md()
            .border_1()
            .border_color(gpui::Hsla::from(colors.foreground).opacity(0.5))
            .hover(|button| button.bg(gpui::Hsla::from(colors.foreground).opacity(0.1)))
            .cursor_pointer()
            .child(TURN_ON_TERMINALS)
            .on_click(cx.listener(|this, _, window, cx| this.allow_terminals(window, cx)));
        div()
            .flex()
            .flex_col()
            .items_start()
            .gap_3()
            .child(
                div()
                    .font_weight(gpui::FontWeight::SEMIBOLD)
                    .child(TERMINALS_ARE_OFF),
            )
            // Before the text, so that it can be pressed also in a small terminal.
            .child(button)
            .child(div().opacity(0.8).child(WHAT_ALLOWING_TERMINALS_MEANS))
    }
}

/// What it is, the minutes left, and a cross that ends it. `name` and `of_tab` are for its IDs.
fn render_entry_of_bar<WhenPressed: Fn(&gpui::ClickEvent, &mut Window, &mut gpui::App) + 'static>(
    terminal_id: &str,
    name: &str,
    of_tab: &str,
    label: String,
    time_left: Option<Duration>,
    foreground: Hsla,
    when_the_cross_is_pressed: WhenPressed,
) -> impl IntoElement + use<WhenPressed> {
    let minutes_left = time_left.map(|left| {
        let minutes = left.as_secs().div_ceil(60).max(1);
        div()
            .opacity(0.6)
            .debug_selector(|| format!("minutes left of {name} of terminal {terminal_id}"))
            .child(format!("{minutes} min"))
    });
    let cross = div()
        .id(gpui::SharedString::from(format!("remove {name}{of_tab}")))
        .debug_selector(|| format!("remove {name} of terminal {terminal_id}"))
        .px_1()
        .rounded_sm()
        .cursor_pointer()
        .hover(move |cross| cross.bg(foreground.opacity(0.15)))
        .child("×")
        .on_click(when_the_cross_is_pressed);
    div()
        .flex()
        .items_center()
        .gap_1()
        .pl_2()
        .rounded_md()
        .bg(foreground.opacity(0.08))
        .debug_selector(|| format!("{name} of terminal {terminal_id}"))
        .child(label)
        .children(minutes_left)
        .child(cross)
}

impl Render for PlaceOfTerminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let place = div()
            .size_full()
            .flex()
            .flex_col()
            // Long text wraps, and never makes it wider than its place.
            .min_w_0()
            .overflow_hidden()
            .bg(self.colors.background)
            .text_color(self.colors.foreground)
            .debug_selector(|| format!("terminal {}", self.id));
        if let StateOfShell::NotAllowed = &self.shell {
            self._redrawing_the_bar = None;
            return place.track_focus(&self.focus).child(
                div()
                    .p_4()
                    .child(self.render_question_whether_to_allow_terminals(cx)),
            );
        }
        let place = place.child(self.render_bar_of_sites(cx));
        // The shell, or its message, gets the rest of the height. Around the shell too, to know
        // whether it has the keyboard.
        let below = div()
            .flex_1()
            .min_h_0()
            .min_w_0()
            .overflow_hidden()
            .track_focus(&self.focus);
        let message = match &self.shell {
            StateOfShell::Running { shell, .. } => {
                return place.child(
                    below
                        .capture_key_down(cx.listener(|_, event, window, cx| {
                            Self::send_shift_enter_and_shift_tab_without_their_text(
                                event, window, cx,
                            )
                        }))
                        .child(shell.view()),
                );
            }
            StateOfShell::Ended | StateOfShell::NotAllowed => SHELL_HAS_ENDED.to_string(),
            StateOfShell::CouldNotStart(why) => {
                format!("Your shell couldn't start: {why}. Press Enter to try again.")
            }
        };
        place.child(below
            .p_3()
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, window, cx| {
                let keystroke = &event.keystroke;
                if keystroke.key == "enter" && !keystroke.modifiers.modified() {
                    cx.stop_propagation();
                    this.start_shell(window, cx);
                    this.give_keyboard(window, cx);
                }
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| {
                    window.focus(&this.focus, cx);
                }),
            )
            .child(message))
    }
}
