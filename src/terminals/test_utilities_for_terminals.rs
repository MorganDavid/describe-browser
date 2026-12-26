//! For tests: stands in for Ghostty, so that no test starts a real shell. A fake shell runs the
//! start script as far as its secret, as bash would, and deletes it. Its view has the key
//! context of a terminal, and notes every key it gets.

use super::{ColorsOfTerminal, PlaceOfTerminal, RunningShell, ShellToStart, TerminalEngine};
use gpui::{
    AnyView, App, AppContext as _, Context, Entity, FocusHandle, Focusable, IntoElement,
    KeyDownEvent, Render, Window, div, prelude::*,
};
use std::{
    cell::RefCell,
    fs,
    rc::{Rc, Weak},
};

/// Everything the fake shells did, for tests to look at and change.
#[derive(Clone, Default)]
pub struct FakeTerminals {
    /// Every shell that started, in order, also those that have ended.
    pub shells: Rc<RefCell<Vec<FakeShell>>>,
    /// The next start fails with this, once.
    pub next_start_fails_with: Rc<RefCell<Option<String>>>,
}

#[derive(Clone)]
pub struct FakeShell {
    pub state: Entity<StateOfFakeShell>,
    /// Gone once the place has dropped the shell: what ends a real one.
    is_kept: Weak<()>,
}

pub struct StateOfFakeShell {
    pub command: String,
    pub working_directory: std::path::PathBuf,
    pub secret: String,
    pub colors: ColorsOfTerminal,
    pub is_shown: bool,
    pub has_ended: bool,
    /// As GPUI gave them, such as `ctrl-r` or `shift-enter` with no text.
    pub keys: Vec<String>,
    focus: FocusHandle,
}

impl FakeTerminals {
    pub fn engine(&self) -> Box<dyn TerminalEngine> {
        Box::new(self.clone())
    }

    /// The last that started.
    pub fn newest(&self) -> FakeShell {
        self.shells
            .borrow()
            .last()
            .cloned()
            .expect("a shell started")
    }

    pub fn count(&self) -> usize {
        self.shells.borrow().len()
    }

    /// Those that haven't been dropped.
    pub fn count_kept(&self) -> usize {
        let shells = self.shells.borrow();
        shells.iter().filter(|shell| shell.is_kept()).count()
    }
}

impl FakeShell {
    pub fn read<'a>(&self, cx: &'a App) -> &'a StateOfFakeShell {
        self.state.read(cx)
    }

    pub fn is_kept(&self) -> bool {
        self.is_kept.strong_count() > 0
    }

    /// As if you typed `exit`.
    pub fn end(&self, cx: &mut App) {
        self.state.update(cx, |state, _| state.has_ended = true);
    }
}

impl TerminalEngine for FakeTerminals {
    fn start_shell(
        &self,
        shell: ShellToStart,
        _: &mut Window,
        cx: &mut Context<PlaceOfTerminal>,
    ) -> Result<Box<dyn RunningShell>, String> {
        if let Some(why) = self.next_start_fails_with.borrow_mut().take() {
            return Err(why);
        }
        let secret = run_start_script_as_far_as_its_secret(&shell.command);
        let state = cx.new(|cx| StateOfFakeShell {
            command: shell.command,
            working_directory: shell.working_directory,
            secret,
            colors: shell.colors,
            is_shown: false,
            has_ended: false,
            keys: Vec::new(),
            focus: cx.focus_handle(),
        });
        let kept = Rc::new(());
        self.shells.borrow_mut().push(FakeShell {
            state: state.clone(),
            is_kept: Rc::downgrade(&kept),
        });
        Ok(Box::new(RunningFakeShell { state, _kept: kept }))
    }
}

/// What bash does with the script, up to the login shell. Returns the secret it exported.
fn run_start_script_as_far_as_its_secret(command: &str) -> String {
    let path = command
        .strip_prefix("/bin/bash '")
        .and_then(|path| path.strip_suffix('\''))
        .expect("the command runs a start script");
    let script = fs::read_to_string(path).expect("the start script is there");
    fs::remove_file(path).unwrap();
    let mut lines = script.lines();
    let export = lines.find_map(|line| line.strip_prefix("export DESCRIBE_TERMINAL_SECRET="));
    export.expect("the script exports a secret").to_string()
}

struct RunningFakeShell {
    state: Entity<StateOfFakeShell>,
    _kept: Rc<()>,
}

impl RunningShell for RunningFakeShell {
    fn view(&self) -> AnyView {
        self.state.clone().into()
    }

    fn has_ended(&self, cx: &App) -> bool {
        self.state.read(cx).has_ended
    }

    fn show_or_hide(&self, is_shown: bool, cx: &mut App) {
        self.state.update(cx, |state, _| state.is_shown = is_shown);
    }

    fn recolor(&self, colors: ColorsOfTerminal, cx: &mut App) -> Result<(), String> {
        self.state.update(cx, |state, _| state.colors = colors);
        Ok(())
    }

    fn give_keyboard(&self, window: &mut Window, cx: &mut App) {
        let focus = self.state.read(cx).focus.clone();
        window.focus(&focus, cx);
    }
}

impl Focusable for StateOfFakeShell {
    fn focus_handle(&self, _: &App) -> FocusHandle {
        self.focus.clone()
    }
}

impl Render for StateOfFakeShell {
    fn render(&mut self, _: &mut Window, cx: &mut Context<Self>) -> impl IntoElement {
        // As the library's own view.
        div()
            .key_context(super::KEY_CONTEXT_OF_TERMINALS)
            .track_focus(&self.focus)
            .size_full()
            .debug_selector(|| "fake shell".into())
            .on_key_down(cx.listener(|this, event: &KeyDownEvent, _, _| {
                let keystroke = &event.keystroke;
                let text = match &keystroke.key_char {
                    Some(text) => format!(" {text:?}"),
                    None => " with no text".into(),
                };
                let modifiers = keystroke.modifiers;
                let held = [
                    (modifiers.platform, "cmd-"),
                    (modifiers.control, "ctrl-"),
                    (modifiers.alt, "alt-"),
                    (modifiers.shift, "shift-"),
                ];
                let held: String = held
                    .iter()
                    .filter(|(is, _)| *is)
                    .map(|(_, name)| *name)
                    .collect();
                this.keys.push(format!("{held}{}{text}", keystroke.key));
            }))
            .on_mouse_down(
                gpui::MouseButton::Left,
                cx.listener(|this, _, window, cx| window.focus(&this.focus, cx)),
            )
    }
}
