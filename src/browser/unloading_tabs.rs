//! Unloads the pages of tabs, when the box `deciding_which_tabs_to_unload` says so. This
//! code doesn't decide: it owns the timer and the memory level, collects the facts, and does
//! what it is told. See plans/32-unloading-idle-tabs-plan.md.

use super::{BrowserEvent, Happened};
use crate::{
    browser::Browser,
    causes::Cause,
    deciding_which_tabs_to_unload::{
        FactsAboutOneTab, HowShortMemoryIs, ReasonForUnloadingTab, SettingsForUnloadingTabs,
        decide_which_tabs_to_unload,
    },
    tabs::{Live, ShownInTab, TabId},
};
use futures::{FutureExt, future::join_all, select_biased};
use gpui::Context;
use std::{collections::HashMap, time::Duration, time::SystemTime};

/// How often the browser looks for tabs not shown for long enough.
const LOOK_FOR_TABS_TO_UNLOAD_EVERY: Duration = Duration::from_secs(60);

/// A page that doesn't say by then whether it plays something counts as playing, so it stays.
const LONGEST_WAIT_FOR_PAGES_TO_SAY_WHETHER_THEY_PLAY: Duration = Duration::from_secs(1);

impl Browser {
    /// Call this at the start, and whenever `settings.json` changes. Applies at once.
    pub fn set_settings_for_unloading_tabs(
        &mut self,
        settings: SettingsForUnloadingTabs,
        cx: &mut Context<Self>,
    ) {
        if self.settings_for_unloading_tabs == settings {
            return;
        }
        self.settings_for_unloading_tabs = settings;
        self.unload_tabs_that_should_be_unloaded(SystemTime::now(), cx);
    }

    /// From macOS. When memory is short, tabs are unloaded at once, and sooner than usual.
    pub fn hear_how_short_memory_is(&mut self, level: HowShortMemoryIs, cx: &mut Context<Self>) {
        self.how_short_memory_is = level;
        if level != HowShortMemoryIs::NotShort {
            self.unload_tabs_that_should_be_unloaded(SystemTime::now(), cx);
        }
    }

    pub(super) fn check_every_minute_which_tabs_to_unload(cx: &mut Context<Self>) {
        cx.spawn(async move |browser, cx| {
            loop {
                cx.background_executor()
                    .timer(LOOK_FOR_TABS_TO_UNLOAD_EVERY)
                    .await;
                let looked = browser.update(cx, |browser, cx| {
                    browser.unload_tabs_that_should_be_unloaded(SystemTime::now(), cx);
                });
                if looked.is_err() {
                    break;
                }
            }
        })
        .detach();
    }

    /// Asks every page that isn't shown whether it plays something, then asks the box which
    /// tabs to unload, as if it were `now`, and unloads them. Tests call this with any time.
    pub fn unload_tabs_that_should_be_unloaded(&mut self, now: SystemTime, cx: &mut Context<Self>) {
        if self.is_deciding_which_tabs_to_unload {
            self.must_decide_again_which_tabs_to_unload = true;
            return;
        }
        // If nothing would go even when no page plays anything, pages needn't be asked.
        let nothing_plays: HashMap<TabId, bool> =
            self.pages.keys().map(|tab| (*tab, false)).collect();
        let facts = self.collect_facts_about_tabs(&nothing_plays);
        let (memory, settings) = (self.how_short_memory_is, self.settings_for_unloading_tabs);
        let might_unload = decide_which_tabs_to_unload(&facts, now, memory, &settings);
        if might_unload.is_empty() {
            return;
        }
        let shown = self.tabs.shown();
        let questions: Vec<_> = self
            .pages
            .iter()
            .filter(|(tab, _)| Some(**tab) != shown)
            .map(|(tab, live)| (*tab, live.page.ask_whether_video_or_audio_plays()))
            .collect();
        self.is_deciding_which_tabs_to_unload = true;
        let executor = cx.background_executor().clone();
        cx.spawn(async move |browser, cx| {
            let answers = questions.into_iter().map(|(tab, answer)| {
                let mut answer = answer.fuse();
                let mut too_late = executor
                    .timer(LONGEST_WAIT_FOR_PAGES_TO_SAY_WHETHER_THEY_PLAY)
                    .fuse();
                async move {
                    let plays = select_biased! {
                        // A page that closed meanwhile can't be unloaded anyway.
                        answer = answer => answer.unwrap_or(true),
                        _ = too_late => true,
                    };
                    (tab, plays)
                }
            });
            let answers: HashMap<TabId, bool> = join_all(answers).await.into_iter().collect();
            // Fails only if the browser has gone.
            browser
                .update(cx, |browser, cx| {
                    browser.is_deciding_which_tabs_to_unload = false;
                    browser.unload_tabs_as_decided(&answers, now, cx);
                    if std::mem::take(&mut browser.must_decide_again_which_tabs_to_unload) {
                        browser.unload_tabs_that_should_be_unloaded(SystemTime::now(), cx);
                    }
                })
                .ok();
        })
        .detach();
    }

    fn unload_tabs_as_decided(
        &mut self,
        playing: &HashMap<TabId, bool>,
        now: SystemTime,
        cx: &mut Context<Self>,
    ) {
        let facts = self.collect_facts_about_tabs(playing);
        let how_short_memory_is = self.how_short_memory_is;
        let settings = self.settings_for_unloading_tabs;
        for unload in decide_which_tabs_to_unload(&facts, now, how_short_memory_is, &settings) {
            self.unload_tab(unload.tab, unload.because, cx);
        }
    }

    /// `playing` says which pages play something. One that wasn't asked counts as playing,
    /// because its page is newer than the question.
    fn collect_facts_about_tabs(&self, playing: &HashMap<TabId, bool>) -> Vec<FactsAboutOneTab> {
        let (shown, in_front) = (self.tabs.shown(), self.tabs.in_front());
        let closing = self.leaving.as_ref().map(|leaving| leaving.tab);
        self.tabs
            .tabs()
            .iter()
            .map(|tab| {
                let live = self.pages.get(&tab.id);
                let state = live.map(|live| live.page.state());
                FactsAboutOneTab {
                    tab: tab.id,
                    has_live_web_page: live.is_some() && tab.shows() == ShownInTab::WebPage,
                    // A mod may draw it, such as over the shown one or beside it.
                    is_shown_or_closing: Some(tab.id) == shown
                        || Some(tab.id) == closing
                        || Some(tab.id) == in_front
                        || live.is_some_and(|live| live.page.is_on_screen()),
                    is_loading: tab.live == Live::Loading,
                    is_playing_video_or_audio: playing.get(&tab.id).copied().unwrap_or(true),
                    is_using_camera_or_microphone: state
                        .is_some_and(|state| state.is_using_camera_or_microphone),
                    last_shown_at: tab.last_viewed_at.unwrap_or(tab.opened_at),
                }
            })
            .collect()
    }

    /// Drops the page, and keeps where it was, so that showing the tab brings it back.
    fn unload_tab(&mut self, tab: TabId, because: ReasonForUnloadingTab, cx: &mut Context<Self>) {
        let Some(live) = self.pages.remove(&tab) else {
            return;
        };
        let saved = live.page.save_state();
        drop(live);
        self.saved_states_of_unloaded_tabs.insert(tab, saved);
        self.tabs.update(tab, cx, |tab| tab.live = Live::Unloaded);
        let what = Happened::TabUnloaded { tab, because };
        cx.emit(BrowserEvent {
            what,
            cause: Cause::browser(),
        });
    }
}

/// Only that the browser does what the box answers, with the web engine faked. The rules
/// themselves are tested in the box.
#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        browser::{NewTab, ZoomChange},
        fake_web_engine::FakeWeb,
    };
    use gpui::{
        AppContext as _, Entity, IntoElement, Render, TestAppContext, VisualTestContext, Window,
        div,
    };
    use std::{cell::RefCell, rc::Rc};

    const HOUR: Duration = Duration::from_secs(60 * 60);

    struct EmptyWindow;

    impl Render for EmptyWindow {
        fn render(&mut self, _: &mut Window, _: &mut Context<Self>) -> impl IntoElement {
            div()
        }
    }

    struct OpenBrowser<'a> {
        web: FakeWeb,
        browser: Entity<Browser>,
        cx: &'a mut VisualTestContext,
        /// Every `TabUnloaded`, in order.
        unloaded: Rc<RefCell<Vec<(TabId, ReasonForUnloadingTab)>>>,
    }

    fn open_browser(cx: &mut TestAppContext) -> OpenBrowser<'_> {
        let (web, events) = FakeWeb::new();
        let engine = Box::new(web.clone());
        let made = Rc::new(RefCell::new(None));
        let made_in_window = made.clone();
        let (_, cx) = cx.add_window_view(|window, cx| {
            let browser = cx.new(|cx| Browser::new(engine, events, |_| {}, window, cx));
            made_in_window.replace(Some(browser));
            EmptyWindow
        });
        let browser: Entity<Browser> = made.take().unwrap();
        let unloaded = Rc::new(RefCell::new(Vec::new()));
        let heard = unloaded.clone();
        cx.update(|_, cx| {
            cx.subscribe(&browser, move |_, event: &BrowserEvent, _| {
                if let Happened::TabUnloaded { tab, because } = event.what {
                    heard.borrow_mut().push((tab, because));
                }
            })
            .detach();
        });
        OpenBrowser {
            web,
            browser,
            cx,
            unloaded,
        }
    }

    impl OpenBrowser<'_> {
        /// Opens a tab and shows it, as Cmd+T would.
        fn open_tab(&mut self, url: &str) -> TabId {
            let new_tab = NewTab::with_url(url);
            let tab = new_tab.id;
            self.browser.update_in(self.cx, |browser, window, cx| {
                browser.open(new_tab, Cause::browser(), window, cx).unwrap();
            });
            self.cx.run_until_parked();
            tab
        }

        fn show(&mut self, tab: TabId) {
            self.browser.update_in(self.cx, |browser, window, cx| {
                browser.show(tab, true, Cause::browser(), window, cx);
            });
            self.cx.run_until_parked();
        }

        /// As if it were this much later.
        fn look_for_tabs_to_unload_after(&mut self, later: Duration) {
            let now = SystemTime::now() + later;
            self.browser.update(self.cx, |browser, cx| {
                browser.unload_tabs_that_should_be_unloaded(now, cx);
            });
            self.cx.run_until_parked();
        }

        fn set_settings(&mut self, minutes: Option<u32>, maximum: Option<usize>) {
            let settings = SettingsForUnloadingTabs {
                minutes_before_unloading_a_tab_not_shown: minutes,
                maximum_tabs_with_a_loaded_page: maximum,
            };
            self.browser.update(self.cx, |browser, cx| {
                browser.set_settings_for_unloading_tabs(settings, cx);
            });
            self.cx.run_until_parked();
        }

        fn live(&mut self, tab: TabId) -> Live {
            self.browser
                .read_with(self.cx, |browser, _| browser.tabs.tab(tab).unwrap().live)
        }

        fn take_unloaded(&self) -> Vec<(TabId, ReasonForUnloadingTab)> {
            self.unloaded.take()
        }
    }

    #[gpui::test]
    fn a_tab_not_shown_for_longer_than_the_setting_is_unloaded(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        let first = open.open_tab("https://first.example/");
        let second = open.open_tab("https://second.example/");

        open.look_for_tabs_to_unload_after(HOUR - Duration::from_secs(60));
        assert!(open.take_unloaded().is_empty());
        assert!(open.web.is_open(first));

        open.look_for_tabs_to_unload_after(HOUR + Duration::from_secs(60));
        assert_eq!(
            open.take_unloaded(),
            [(first, ReasonForUnloadingTab::NotShownForAWhile)]
        );
        assert!(!open.web.is_open(first));
        assert_eq!(open.live(first), Live::Unloaded);
        // The shown one never goes.
        assert!(open.web.is_open(second));
    }

    /// Such as a page that a mod draws over the shown one, or beside it.
    #[gpui::test]
    fn a_page_on_screen_or_in_front_stays_although_its_tab_isnt_shown(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        let drawn_by_a_mod = open.open_tab("https://drawn.example/");
        let in_front = open.open_tab("https://in-front.example/");
        let neither = open.open_tab("https://neither.example/");
        // Opening shows it.
        open.open_tab("https://shown.example/");
        open.web.set_on_screen(drawn_by_a_mod, true);
        open.browser.update_in(open.cx, |browser, window, cx| {
            browser.put_in_front(in_front, window, cx);
        });
        open.cx.run_until_parked();

        open.look_for_tabs_to_unload_after(HOUR + Duration::from_secs(60));
        assert_eq!(
            open.take_unloaded(),
            [(neither, ReasonForUnloadingTab::NotShownForAWhile)]
        );
        assert!(open.web.is_open(drawn_by_a_mod) && open.web.is_open(in_front));

        open.web.set_on_screen(drawn_by_a_mod, false);
        open.look_for_tabs_to_unload_after(HOUR + Duration::from_secs(60));
        assert_eq!(
            open.take_unloaded(),
            [(drawn_by_a_mod, ReasonForUnloadingTab::NotShownForAWhile)]
        );
    }

    #[gpui::test]
    fn opening_one_tab_more_than_the_maximum_unloads_the_tab_shown_longest_ago(
        cx: &mut TestAppContext,
    ) {
        let mut open = open_browser(cx);
        let maximum = SettingsForUnloadingTabs::default()
            .maximum_tabs_with_a_loaded_page
            .unwrap();
        let tabs: Vec<_> = (0..maximum)
            .map(|number| open.open_tab(&format!("https://{number}.example/")))
            .collect();
        assert!(open.take_unloaded().is_empty());
        assert_eq!(open.web.open_tabs().len(), maximum);

        let one_too_many = open.open_tab("https://one-too-many.example/");
        assert_eq!(
            open.take_unloaded(),
            [(tabs[0], ReasonForUnloadingTab::TooManyTabsLoaded)]
        );
        assert_eq!(open.web.open_tabs().len(), maximum);
        assert!(open.web.is_open(one_too_many));
        assert_eq!(open.live(tabs[0]), Live::Unloaded);

        // Showing it loads it again, so the next one shown longest ago goes.
        open.show(tabs[0]);
        assert_eq!(
            open.take_unloaded(),
            [(tabs[1], ReasonForUnloadingTab::TooManyTabsLoaded)]
        );
        assert_eq!(open.web.open_tabs().len(), maximum);
    }

    #[gpui::test]
    fn a_lower_maximum_applies_at_once_and_none_turns_it_off(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        open.set_settings(None, None);
        let tabs: Vec<_> = (0..4)
            .map(|number| open.open_tab(&format!("https://{number}.example/")))
            .collect();
        assert!(open.take_unloaded().is_empty());

        open.set_settings(None, Some(2));
        let reason = ReasonForUnloadingTab::TooManyTabsLoaded;
        assert_eq!(open.take_unloaded(), [(tabs[0], reason), (tabs[1], reason)]);
        assert_eq!(open.web.open_tabs(), [tabs[2], tabs[3]]);

        // Without a timer, time doesn't matter.
        open.look_for_tabs_to_unload_after(HOUR * 100);
        assert!(open.take_unloaded().is_empty());
    }

    #[gpui::test]
    fn tabs_that_play_or_use_the_camera_stay_and_the_next_goes(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        open.set_settings(None, Some(2));
        let playing = open.open_tab("https://video.example/");
        open.web.set_playing_video_or_audio(playing, true);
        let calling = open.open_tab("https://call.example/");
        open.web
            .set_using_camera_or_microphone(calling, true, open.cx);
        let quiet = open.open_tab("https://quiet.example/");
        let shown = open.open_tab("https://shown.example/");

        let reason = ReasonForUnloadingTab::TooManyTabsLoaded;
        assert_eq!(open.take_unloaded(), [(quiet, reason)]);
        // More than the maximum, because the others are protected.
        assert_eq!(open.web.open_tabs(), [playing, calling, shown]);

        // A paused video can go.
        open.web.set_playing_video_or_audio(playing, false);
        open.look_for_tabs_to_unload_after(Duration::ZERO);
        assert_eq!(open.take_unloaded(), [(playing, reason)]);
    }

    #[gpui::test]
    fn a_page_that_does_not_answer_counts_as_playing(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        let busy = open.open_tab("https://busy.example/");
        open.web.make_busy(busy);
        let quiet = open.open_tab("https://quiet.example/");
        open.open_tab("https://shown.example/");

        open.look_for_tabs_to_unload_after(HOUR * 2);
        // It waits for the busy page, at most a second.
        assert!(open.take_unloaded().is_empty());
        open.cx
            .executor()
            .advance_clock(LONGEST_WAIT_FOR_PAGES_TO_SAY_WHETHER_THEY_PLAY);
        open.cx.run_until_parked();
        let reason = ReasonForUnloadingTab::NotShownForAWhile;
        assert_eq!(open.take_unloaded(), [(quiet, reason)]);
        assert!(open.web.is_open(busy));
    }

    #[gpui::test]
    fn showing_an_unloaded_tab_brings_back_where_it_was(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        let first = open.open_tab("https://first.example/");
        open.web.set_title(first, "First", open.cx);
        open.web
            .set_url(first, "https://first.example/scrolled", open.cx);
        open.browser.update(open.cx, |browser, _| {
            browser.zoom(first, ZoomChange::In);
        });
        open.open_tab("https://second.example/");
        open.look_for_tabs_to_unload_after(HOUR * 2);
        assert_eq!(open.live(first), Live::Unloaded);

        // Like WebKit, it takes a moment.
        open.web.pages_keep_loading.set(true);
        open.show(first);
        let saved = FakeWeb::saved_state_of("https://first.example/scrolled", 1.1);
        assert_eq!(open.web.restored_from(first), Some(saved));
        let calls = open.web.calls(first);
        assert_eq!(calls, ["restore https://first.example/scrolled"]);
        assert_eq!(open.live(first), Live::Loading);
        // The page has no title yet, so the one from before stays.
        open.browser.read_with(open.cx, |browser, _| {
            let tab = browser.tabs.tab(first).unwrap();
            assert_eq!(tab.title, "First");
            assert_eq!(tab.url, "https://first.example/scrolled");
        });
    }

    #[gpui::test]
    fn when_memory_is_short_tabs_are_unloaded_at_once(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        let first = open.open_tab("https://first.example/");
        open.open_tab("https://second.example/");
        open.browser.update(open.cx, |browser, cx| {
            browser.hear_how_short_memory_is(HowShortMemoryIs::VeryShort, cx);
        });
        open.cx.run_until_parked();
        assert_eq!(
            open.take_unloaded(),
            [(first, ReasonForUnloadingTab::MemoryIsShort)]
        );
    }

    #[gpui::test]
    fn the_timer_looks_every_minute(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        // Unloads every tab not shown, so the timer is all that is missing.
        open.set_settings(Some(0), None);
        let first = open.open_tab("https://first.example/");
        // Loading protects it from the look when the second page is made.
        open.web
            .start_to_load(first, "https://first.example/", open.cx);
        open.open_tab("https://second.example/");
        open.web.set_title(first, "First", open.cx);
        assert!(open.take_unloaded().is_empty());
        open.cx
            .executor()
            .advance_clock(LOOK_FOR_TABS_TO_UNLOAD_EVERY);
        open.cx.run_until_parked();
        let reason = ReasonForUnloadingTab::NotShownForAWhile;
        assert_eq!(open.take_unloaded(), [(first, reason)]);
    }

    #[gpui::test]
    fn an_unloaded_tab_that_goes_elsewhere_or_closes_forgets_where_it_was(cx: &mut TestAppContext) {
        let mut open = open_browser(cx);
        let first = open.open_tab("https://first.example/");
        let second = open.open_tab("https://second.example/");
        let third = open.open_tab("https://third.example/");
        open.look_for_tabs_to_unload_after(HOUR * 2);
        assert_eq!(open.take_unloaded().len(), 2);

        open.browser.update_in(open.cx, |browser, window, cx| {
            let url = "https://elsewhere.example/";
            browser
                .navigate(first, url, Cause::browser(), window, cx)
                .unwrap();
            browser.close(second, Cause::browser(), window, cx);
        });
        open.cx.run_until_parked();
        assert_eq!(open.web.calls(first), ["load https://elsewhere.example/"]);
        open.browser.read_with(open.cx, |browser, _| {
            assert_eq!(browser.saved_states_of_unloaded_tabs.len(), 0);
        });
        assert!(open.web.is_open(third));
    }
}
