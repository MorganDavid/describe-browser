//! What data mods can hear about: the names of events, their types, and the plain data
//! that comes with each. See docs/12-hooks-plan.md#all-events.

use super::plain_tab;
use crate::{
    browser::{BrowserEvent, Happened},
    causes::Asker,
    tabs::TabId,
};
use gpui_shell::{HostObject, HostValue};

/// A data mod that lists any other name is refused. Keep this in step with
/// [`TYPES_OF_EVENTS`].
pub(super) const NAMES_OF_EVENTS: [&str; 4] =
    [BROWSER_STARTED, "tab.onOpen", "tab.onShow", "tab.onClose"];
pub(super) const BROWSER_STARTED: &str = "browser.onStart";

/// Without a catch-all, so that `check` finds misspelled names.
pub(super) const TYPES_OF_EVENTS: &str = r#"
  type Tab = import("core/tabs").Tab;
  /** The name of a mod, `"page"` for a website, or `"browser"` for a shortcut or the browser itself. */
  type Asker = "page" | "browser" | (string & {});

  /**
   * What can happen. Each gets one object, and what it returns is ignored. A tab is a
   * copy from that moment, so it has the title of a tab that has closed.
   */
  export interface Events {
    /** Your tabs are back, and every data mod runs. Not again if this mod is added or saved later. */
    "browser.onStart"?(): void | Promise<void>;
    /** A tab opened. Not for tabs that come back when the browser starts. */
    "tab.onOpen"?(event: { tab: Tab, openedBy: Asker }): void | Promise<void>;
    /** Another tab came on screen. `previousTabId` may just have closed, or is `null`. */
    "tab.onShow"?(event: { tabId: string, previousTabId: string | null }): void | Promise<void>;
    /** A tab closed. `wasShown` says whether it was on screen. */
    "tab.onClose"?(event: { tab: Tab, closedBy: Asker, wasShown: boolean }): void | Promise<void>;
  }
"#;

/// The name of an event, and what comes with it.
pub(super) fn describe_event(event: &BrowserEvent) -> (&'static str, HostValue) {
    let asker = plain_asker(&event.cause.asker);
    let (name, plain) = match &event.what {
        Happened::TabOpened { tab } => (
            "tab.onOpen",
            HostObject::new()
                .field("tab", plain_tab(tab))
                .field("openedBy", asker),
        ),
        Happened::TabShown { tab, previous } => (
            "tab.onShow",
            HostObject::new()
                .field("tabId", tab.to_string())
                .field("previousTabId", previous.as_ref().map(TabId::to_string)),
        ),
        Happened::TabClosed { tab, was_shown } => (
            "tab.onClose",
            HostObject::new()
                .field("tab", plain_tab(tab))
                .field("closedBy", asker)
                .field("wasShown", *was_shown),
        ),
    };
    (name, plain.into())
}

fn plain_asker(asker: &Asker) -> &str {
    match asker {
        Asker::Browser => "browser",
        Asker::Page => "page",
        Asker::Mod(mod_id) => mod_id,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_event_has_a_type() {
        let declared = TYPES_OF_EVENTS.lines().filter_map(|line| {
            let name = line.trim().strip_prefix('"')?;
            name.split_once("\"?(").map(|(name, _)| name)
        });
        assert_eq!(declared.collect::<Vec<_>>(), NAMES_OF_EVENTS);
    }
}
