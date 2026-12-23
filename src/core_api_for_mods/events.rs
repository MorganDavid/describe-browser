//! What data mods can hear about: the names of events, their types, and the plain data
//! that comes with each. See plans/12-hooks-plan.md#all-events.

use super::{
    core_downloads::describe_download,
    decisions::{describe_link_press, plain_place},
    plain_tab,
};
use crate::{
    browser::{BrowserEvent, Happened, LinkDecision},
    causes::Asker,
    deciding_which_tabs_to_unload::ReasonForUnloadingTab,
    downloads::DownloadEvent,
    tabs::TabId,
};
use gpui_shell::{HostObject, HostValue};

/// A data mod that lists any other name is refused. Keep this in step with
/// [`TYPES_OF_EVENTS`].
pub(super) const NAMES_OF_EVENTS: [&str; 12] = [
    BROWSER_STARTED,
    "tab.onOpen",
    "tab.onShow",
    "tab.onClose",
    "tab.onUnload",
    "link.onPress",
    "page.onNavigate",
    "page.onLoad",
    "page.onLoadFail",
    DOWNLOAD_STARTED,
    DOWNLOAD_FINISHED,
    DOWNLOAD_FAILED,
];
pub(super) const BROWSER_STARTED: &str = "browser.onStart";
const DOWNLOAD_STARTED: &str = "download.onStart";
const DOWNLOAD_FINISHED: &str = "download.onFinish";
const DOWNLOAD_FAILED: &str = "download.onFail";

/// Without a catch-all, so that `check` finds misspelled names.
pub(super) const TYPES_OF_EVENTS: &str = include_str!("../../types/core-data-events.d.ts");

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
            let (place, url, new_hidden_tab_kind, new_tab_is_left_out_of_tab_lists) = match decision
            {
                LinkDecision::Nowhere => ("nowhere", &press.url, None, false),
                LinkDecision::Open {
                    place,
                    url,
                    new_hidden_tab_kind,
                    new_tab_is_left_out_of_tab_lists,
                } => (
                    plain_place(*place),
                    url,
                    new_hidden_tab_kind.as_deref(),
                    *new_tab_is_left_out_of_tab_lists,
                ),
            };
            let event = describe_link_press(*tab, press)
                .field("url", url.as_str())
                .field("where", place)
                .field(
                    "newTabIsLeftOutOfTabLists",
                    new_tab_is_left_out_of_tab_lists,
                );
            let event = match new_hidden_tab_kind {
                Some(new_hidden_tab_kind) => event.field("newHiddenTabKind", new_hidden_tab_kind),
                None => event,
            };
            ("link.onPress", event)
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
        Happened::TabUnloaded { tab, because } => (
            "tab.onUnload",
            HostObject::new()
                .field("tabId", tab.to_string())
                .field("because", plain_reason_for_unloading(*because)),
        ),
    };
    (name, plain.into())
}

fn plain_reason_for_unloading(because: ReasonForUnloadingTab) -> &'static str {
    match because {
        ReasonForUnloadingTab::NotShownForAWhile => "notShownForAWhile",
        ReasonForUnloadingTab::MemoryIsShort => "memoryIsShort",
        ReasonForUnloadingTab::TooManyTabsLoaded => "tooManyLoaded",
    }
}

/// The same for what happened to a download.
pub(super) fn describe_download_event(event: &DownloadEvent) -> (&'static str, HostValue) {
    match event {
        DownloadEvent::Started(download) => (
            DOWNLOAD_STARTED,
            HostObject::new()
                .field("download", describe_download(download))
                .into(),
        ),
        DownloadEvent::Finished(download) => (
            DOWNLOAD_FINISHED,
            HostObject::new()
                .field("download", describe_download(download))
                .into(),
        ),
        DownloadEvent::Failed { download, problem } => (
            DOWNLOAD_FAILED,
            HostObject::new()
                .field("download", describe_download(download))
                .field("problem", problem.as_str())
                .into(),
        ),
    }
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
