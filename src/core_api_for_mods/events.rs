//! What data mods can hear about: the names of events, their types, and the plain data
//! that comes with each. See docs/12-hooks-plan.md#all-events.

use super::{
    decisions::{describe_link_press, plain_place},
    plain_tab,
};
use crate::{
    browser::{BrowserEvent, Happened, LinkDecision},
    causes::Asker,
    tabs::TabId,
};
use gpui_shell::{HostObject, HostValue};

/// A data mod that lists any other name is refused. Keep this in step with
/// [`TYPES_OF_EVENTS`].
pub(super) const NAMES_OF_EVENTS: [&str; 8] = [
    BROWSER_STARTED,
    "tab.onOpen",
    "tab.onShow",
    "tab.onClose",
    "link.onPress",
    "page.onNavigate",
    "page.onLoad",
    "page.onLoadFail",
];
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
    /** A link was clicked. `url` and `where` are what was decided. With `nowhere`, `url` is the link's own. */
    "link.onPress"?(event: {
      tabId: string,
      url: string,
      modifiers: ModifierKey[],
      mouseButton: "left" | "middle",
      where: LinkPlace | "nowhere",
    }): void | Promise<void>;
    /** A tab has another address than before. Also if the website changed it without loading anything. */
    "page.onNavigate"?(event: { tabId: string, url: string }): void | Promise<void>;
    /** A page has finished loading, which took `milliseconds`. `title` may be empty, and may change later. */
    "page.onLoad"?(event: { tabId: string, url: string, title: string, milliseconds: number }): void | Promise<void>;
    /** A page couldn't load. `problem` says why, in words for people. */
    "page.onLoadFail"?(event: { tabId: string, url: string, problem: string }): void | Promise<void>;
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
        Happened::LinkPressed {
            tab,
            press,
            decision,
        } => {
            let (place, url) = match decision {
                LinkDecision::Nowhere => ("nowhere", &press.url),
                LinkDecision::Open { place, url } => (plain_place(*place), url),
            };
            (
                "link.onPress",
                describe_link_press(*tab, press)
                    .field("url", url.as_str())
                    .field("where", place),
            )
        }
        Happened::PageReached { tab, url } => ("page.onNavigate", plain_page(*tab, url)),
        Happened::PageLoaded {
            tab,
            url,
            title,
            took,
        } => (
            "page.onLoad",
            plain_page(*tab, url)
                .field("title", title.as_str())
                .field("milliseconds", took.as_millis() as f64),
        ),
        Happened::PageFailed { tab, url, problem } => (
            "page.onLoadFail",
            plain_page(*tab, url).field("problem", problem.as_str()),
        ),
    };
    (name, plain.into())
}

fn plain_page(tab: TabId, url: &str) -> HostObject {
    HostObject::new()
        .field("tabId", tab.to_string())
        .field("url", url)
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
