//! What one terminal's place in the layout shows: its shell, or why there is none, and how to
//! start one again.

use super::{
    ColorsOfTerminal, RunningShell, ShellToStart, WhatStartsShells,
    start_scripts::{FolderOfStartScripts, Secret},
};
use crate::permissions::{Permissions, WHAT_ALLOWING_TERMINALS_MEANS};
use gpui::{
    Context, Entity, FocusHandle, IntoElement, KeyDownEvent, Keystroke, PlatformInput, Render,
    Subscription, Task, Window, div, prelude::*,
};
use std::{rc::Rc, time::Duration};

/// How often a running shell is asked whether it has ended. The library doesn't say.
const TIME_BETWEEN_LOOKS_AT_THE_SHELL: Duration = Duration::from_millis(250);

const SHELL_HAS_ENDED: &str = "The shell ended. Press Enter to start a new one.";
pub(super) const TERMINALS_ARE_OFF: &str = "Terminals are off";
pub(super) const TURN_ON_TERMINALS: &str = "Turn On Terminals";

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
        };
        this.start_shell(window, cx);
        this
    }

    /// Taking the permission away ends the shell at once. Giving it starts one.
    fn follow_permissions(&mut self, window: &mut Window, cx: &mut Context<Self>) {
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
            .write_start_script(&secret)?;
        let shell = ShellToStart {
            command: script.command.clone(),
            working_directory: starts_shells.home_folder.clone(),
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

impl Render for PlaceOfTerminal {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        let place = div()
            .size_full()
            // Long text wraps, and never makes it wider than its place.
            .min_w_0()
            .overflow_hidden()
            .bg(self.colors.background)
            .text_color(self.colors.foreground)
            .debug_selector(|| format!("terminal {}", self.id))
            // Around the shell too, to know whether it has the keyboard.
            .track_focus(&self.focus);
        let message = match &self.shell {
            StateOfShell::Running { shell, .. } => {
                return place
                    .capture_key_down(cx.listener(|_, event, window, cx| {
                        Self::send_shift_enter_and_shift_tab_without_their_text(event, window, cx)
                    }))
                    .child(shell.view());
            }
            StateOfShell::NotAllowed => {
                return place
                    .p_4()
                    .child(self.render_question_whether_to_allow_terminals(cx));
            }
            StateOfShell::Ended => SHELL_HAS_ENDED.to_string(),
            StateOfShell::CouldNotStart(why) => {
                format!("Your shell couldn't start: {why}. Press Enter to try again.")
            }
        };
        place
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
            .child(message)
    }
}
