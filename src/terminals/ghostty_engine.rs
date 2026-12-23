//! Ghostty draws terminals, through gpui-libghostty, used exactly as it is published. It draws
//! in a view of macOS of its own, over everything that GPUI draws. It runs in this process; the
//! shell is a process of its own. See plans/39-terminals-plan.md.

use super::{ColorsOfTerminal, PlaceOfTerminal, RunningShell, ShellToStart, TerminalEngine};
use crate::theme::Color;
use gpui::{AnyView, App, Context, Entity, Window};
use gpui_libghostty::{
    ClipboardApproval, ClipboardOperation, TerminalColor, TerminalConfiguration, TerminalOptions,
    TerminalTheme,
};
use std::sync::Arc;

#[allow(deprecated)] // Names inside the library, which only its author can change.
mod library {
    gpui_libghostty::bind_gpui!(gpui);
}
use library::Terminal;

pub struct GhosttyEngine;

impl TerminalEngine for GhosttyEngine {
    fn start_shell(
        &self,
        shell: ShellToStart,
        window: &mut Window,
        cx: &mut Context<PlaceOfTerminal>,
    ) -> Result<Box<dyn RunningShell>, String> {
        let mut options = TerminalOptions::new(shell.command, shell.working_directory);
        options.focus_on_spawn = false;
        // Ghostty's own settings, and none of your Ghostty files, with the theme's colours.
        options.configuration = TerminalConfiguration::Custom(describe_colors(shell.colors));
        // A paste of several lines into a program that doesn't mark pastes. Ghostty would ask,
        // and the library can't, so it is accepted: refused, it would look broken. Programs
        // still may not read or write the clipboard themselves.
        options.clipboard_approval = Some(Arc::new(|approval: ClipboardApproval<'_>| {
            approval.operation == ClipboardOperation::Paste
        }));
        let terminal = Terminal::spawn(options, window, cx)?;
        Ok(Box::new(GhosttyShell { terminal }))
    }
}

struct GhosttyShell {
    terminal: Entity<Terminal>,
}

impl RunningShell for GhosttyShell {
    fn view(&self) -> AnyView {
        self.terminal.clone().into()
    }

    fn has_ended(&self, cx: &App) -> bool {
        !self.terminal.read(cx).is_alive()
    }

    fn show_or_hide(&self, is_shown: bool, cx: &mut App) {
        self.terminal
            .update(cx, |terminal, _| terminal.set_visible(is_shown));
    }

    fn recolor(&self, colors: ColorsOfTerminal, cx: &mut App) -> Result<(), String> {
        self.terminal.update(cx, |terminal, _| {
            terminal.update_theme(describe_colors(colors))
        })
    }

    fn give_keyboard(&self, window: &mut Window, cx: &mut App) {
        self.terminal
            .update(cx, |terminal, cx| terminal.focus(window, cx));
    }
}

fn describe_colors(colors: ColorsOfTerminal) -> TerminalTheme {
    let describe = |color: Color| {
        let [red, green, blue] = color.red_green_and_blue();
        TerminalColor::new(red, green, blue)
    };
    TerminalTheme::new(
        describe(colors.background),
        describe(colors.foreground),
        colors.numbered.map(describe),
    )
}
