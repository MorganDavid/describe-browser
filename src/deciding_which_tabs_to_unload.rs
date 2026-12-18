//! Decides which tabs give back the memory of their page. It only decides: it has no state,
//! no timer and no WebKit, and changes nothing. Facts go in, tabs to unload come out. See
//! docs/32-unloading-idle-tabs-plan.md#the-rules.

mod settings_file;

pub use settings_file::read_settings_for_unloading_tabs;

use crate::tabs::TabId;
use std::time::{Duration, SystemTime};

/// What the browser knows about one tab, at the moment it asks.
#[derive(Clone, Debug, PartialEq)]
pub struct FactsAboutOneTab {
    pub tab: TabId,
    /// Tabs with a mod, and tabs that are unloaded or not loaded yet, have none.
    pub has_live_web_page: bool,
    pub is_shown_or_closing: bool,
    pub is_loading: bool,
    /// A paused one doesn't count. A page that didn't answer the question counts as playing.
    pub is_playing_video_or_audio: bool,
    pub is_using_camera_or_microphone: bool,
    /// `last_viewed_at`, or `opened_at` if it was never shown.
    pub last_shown_at: SystemTime,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct SettingsForUnloadingTabs {
    /// `None` turns the timer off.
    pub minutes_before_unloading_a_tab_not_shown: Option<u32>,
    /// `None` turns the limit off.
    pub maximum_tabs_with_a_loaded_page: Option<usize>,
}

impl Default for SettingsForUnloadingTabs {
    fn default() -> Self {
        Self {
            minutes_before_unloading_a_tab_not_shown: Some(60),
            maximum_tabs_with_a_loaded_page: Some(25),
        }
    }
}

/// What macOS says about memory.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum HowShortMemoryIs {
    #[default]
    NotShort,
    Short,
    VeryShort,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ReasonForUnloadingTab {
    NotShownForAWhile,
    MemoryIsShort,
    TooManyTabsLoaded,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TabToUnload {
    pub tab: TabId,
    pub because: ReasonForUnloadingTab,
}

/// When memory is short, a tab not shown for this long is unloaded, whatever the setting.
const MINUTES_BEFORE_UNLOADING_WHEN_MEMORY_IS_SHORT: u32 = 10;

/// Ordered: the tab shown longest ago first.
pub fn decide_which_tabs_to_unload(
    tabs: &[FactsAboutOneTab],
    now: SystemTime,
    how_short_memory_is: HowShortMemoryIs,
    settings: &SettingsForUnloadingTabs,
) -> Vec<TabToUnload> {
    let mut candidates: Vec<&FactsAboutOneTab> = tabs
        .iter()
        .filter(|tab| may_be_unloaded_at_all(tab))
        .collect();
    candidates.sort_by_key(|tab| tab.last_shown_at);
    let (minutes, reason_for_time) = match how_short_memory_is {
        HowShortMemoryIs::NotShort => (
            settings.minutes_before_unloading_a_tab_not_shown,
            ReasonForUnloadingTab::NotShownForAWhile,
        ),
        HowShortMemoryIs::Short => {
            let shortest = settings
                .minutes_before_unloading_a_tab_not_shown
                .map_or(MINUTES_BEFORE_UNLOADING_WHEN_MEMORY_IS_SHORT, |minutes| {
                    minutes.min(MINUTES_BEFORE_UNLOADING_WHEN_MEMORY_IS_SHORT)
                });
            (Some(shortest), ReasonForUnloadingTab::MemoryIsShort)
        }
        HowShortMemoryIs::VeryShort => (Some(0), ReasonForUnloadingTab::MemoryIsShort),
    };
    let has_not_been_shown_for_long_enough = |tab: &FactsAboutOneTab| {
        let Some(minutes) = minutes else {
            return false;
        };
        let not_shown_for = now.duration_since(tab.last_shown_at).unwrap_or_default();
        not_shown_for >= Duration::from_secs(u64::from(minutes) * 60)
    };
    let loaded_now = tabs.iter().filter(|tab| tab.has_live_web_page).count();
    let mut how_many_too_many = settings
        .maximum_tabs_with_a_loaded_page
        .map_or(0, |maximum| loaded_now.saturating_sub(maximum));
    let mut answer = Vec::new();
    for tab in candidates {
        let because = if has_not_been_shown_for_long_enough(tab) {
            ReasonForUnloadingTab::NotShownForAWhile
        } else if how_many_too_many > 0 {
            ReasonForUnloadingTab::TooManyTabsLoaded
        } else {
            continue;
        };
        let because = match because {
            ReasonForUnloadingTab::NotShownForAWhile => reason_for_time,
            other => other,
        };
        how_many_too_many = how_many_too_many.saturating_sub(1);
        answer.push(TabToUnload {
            tab: tab.tab,
            because,
        });
    }
    answer
}

/// Every rule but the time: these protect a tab also from the limit.
fn may_be_unloaded_at_all(tab: &FactsAboutOneTab) -> bool {
    tab.has_live_web_page
        && !tab.is_shown_or_closing
        && !tab.is_loading
        && !tab.is_playing_video_or_audio
        && !tab.is_using_camera_or_microphone
}

#[cfg(test)]
mod tests {
    use super::*;

    const MINUTE: Duration = Duration::from_secs(60);

    fn now() -> SystemTime {
        SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000)
    }

    /// A loaded tab, not shown, idle, last shown this many minutes ago.
    fn tab_shown_minutes_ago(minutes: u64) -> FactsAboutOneTab {
        FactsAboutOneTab {
            tab: TabId::new(),
            has_live_web_page: true,
            is_shown_or_closing: false,
            is_loading: false,
            is_playing_video_or_audio: false,
            is_using_camera_or_microphone: false,
            last_shown_at: now() - MINUTE * minutes as u32,
        }
    }

    fn decide(tabs: &[FactsAboutOneTab], memory: HowShortMemoryIs) -> Vec<TabToUnload> {
        decide_which_tabs_to_unload(tabs, now(), memory, &SettingsForUnloadingTabs::default())
    }

    fn decide_with(
        tabs: &[FactsAboutOneTab],
        settings: SettingsForUnloadingTabs,
    ) -> Vec<TabToUnload> {
        decide_which_tabs_to_unload(tabs, now(), HowShortMemoryIs::NotShort, &settings)
    }

    fn unloads(tab: &FactsAboutOneTab, because: ReasonForUnloadingTab) -> TabToUnload {
        TabToUnload {
            tab: tab.tab,
            because,
        }
    }

    #[test]
    fn a_tab_not_shown_for_the_time_is_unloaded_but_not_before() {
        let old = tab_shown_minutes_ago(60);
        let recent = tab_shown_minutes_ago(59);
        assert_eq!(
            decide(&[old.clone(), recent], HowShortMemoryIs::NotShort),
            [unloads(&old, ReasonForUnloadingTab::NotShownForAWhile)]
        );
    }

    #[test]
    fn the_shown_tab_is_never_unloaded() {
        let shown = FactsAboutOneTab {
            is_shown_or_closing: true,
            ..tab_shown_minutes_ago(600)
        };
        assert_eq!(decide(&[shown], HowShortMemoryIs::VeryShort), []);
    }

    #[test]
    fn a_tab_that_is_loading_stays() {
        let loading = FactsAboutOneTab {
            is_loading: true,
            ..tab_shown_minutes_ago(600)
        };
        assert_eq!(decide(&[loading], HowShortMemoryIs::VeryShort), []);
    }

    #[test]
    fn a_tab_playing_video_stays_but_a_paused_one_goes() {
        let playing = FactsAboutOneTab {
            is_playing_video_or_audio: true,
            ..tab_shown_minutes_ago(600)
        };
        let paused = tab_shown_minutes_ago(600);
        assert_eq!(
            decide(&[playing, paused.clone()], HowShortMemoryIs::NotShort),
            [unloads(&paused, ReasonForUnloadingTab::NotShownForAWhile)]
        );
    }

    #[test]
    fn a_tab_using_the_camera_or_microphone_stays() {
        let calling = FactsAboutOneTab {
            is_using_camera_or_microphone: true,
            ..tab_shown_minutes_ago(600)
        };
        assert_eq!(decide(&[calling], HowShortMemoryIs::VeryShort), []);
    }

    #[test]
    fn tabs_without_a_live_page_are_skipped() {
        let without_page = FactsAboutOneTab {
            has_live_web_page: false,
            ..tab_shown_minutes_ago(600)
        };
        assert_eq!(decide(&[without_page], HowShortMemoryIs::VeryShort), []);
    }

    #[test]
    fn when_memory_is_short_ten_minutes_are_enough() {
        let ten = tab_shown_minutes_ago(10);
        let nine = tab_shown_minutes_ago(9);
        assert_eq!(
            decide(&[ten.clone(), nine], HowShortMemoryIs::Short),
            [unloads(&ten, ReasonForUnloadingTab::MemoryIsShort)]
        );
    }

    #[test]
    fn when_memory_is_very_short_every_tab_but_the_shown_one_goes() {
        let shown = FactsAboutOneTab {
            is_shown_or_closing: true,
            ..tab_shown_minutes_ago(0)
        };
        let just_now = tab_shown_minutes_ago(0);
        assert_eq!(
            decide(&[shown, just_now.clone()], HowShortMemoryIs::VeryShort),
            [unloads(&just_now, ReasonForUnloadingTab::MemoryIsShort)]
        );
    }

    #[test]
    fn memory_pressure_still_unloads_with_the_timer_off() {
        let tab = tab_shown_minutes_ago(10);
        let settings = SettingsForUnloadingTabs {
            minutes_before_unloading_a_tab_not_shown: None,
            maximum_tabs_with_a_loaded_page: None,
        };
        let answer =
            decide_which_tabs_to_unload(&[tab.clone()], now(), HowShortMemoryIs::Short, &settings);
        assert_eq!(
            answer,
            [unloads(&tab, ReasonForUnloadingTab::MemoryIsShort)]
        );
    }

    #[test]
    fn with_one_too_many_loaded_the_tab_shown_longest_ago_goes() {
        let settings = SettingsForUnloadingTabs::default();
        let mut tabs: Vec<_> = (0..26)
            .map(|minutes| tab_shown_minutes_ago(minutes))
            .collect();
        tabs[0].is_shown_or_closing = true;
        let oldest = tabs[25].clone();
        assert_eq!(
            decide_with(&tabs, settings),
            [unloads(&oldest, ReasonForUnloadingTab::TooManyTabsLoaded)]
        );
        // 25 are fine.
        assert_eq!(decide_with(&tabs[..25], settings), []);
    }

    #[test]
    fn a_protected_tab_is_skipped_for_the_limit_and_the_next_goes() {
        let mut tabs: Vec<_> = (0..26)
            .map(|minutes| tab_shown_minutes_ago(minutes))
            .collect();
        tabs[25].is_playing_video_or_audio = true;
        let next_oldest = tabs[24].clone();
        assert_eq!(
            decide_with(&tabs, SettingsForUnloadingTabs::default()),
            [unloads(
                &next_oldest,
                ReasonForUnloadingTab::TooManyTabsLoaded
            )]
        );
    }

    #[test]
    fn when_too_many_are_protected_there_are_more_than_the_limit() {
        let tabs: Vec<_> = (0..26)
            .map(|minutes| FactsAboutOneTab {
                is_playing_video_or_audio: true,
                ..tab_shown_minutes_ago(minutes)
            })
            .collect();
        assert_eq!(decide_with(&tabs, SettingsForUnloadingTabs::default()), []);
    }

    #[test]
    fn the_limit_unloads_as_many_as_are_too_many() {
        let tabs: Vec<_> = (0..5)
            .map(|minutes| tab_shown_minutes_ago(minutes))
            .collect();
        let settings = SettingsForUnloadingTabs {
            minutes_before_unloading_a_tab_not_shown: None,
            maximum_tabs_with_a_loaded_page: Some(2),
        };
        assert_eq!(
            decide_with(&tabs, settings),
            [4, 3, 2].map(|index| unloads(&tabs[index], ReasonForUnloadingTab::TooManyTabsLoaded))
        );
    }

    #[test]
    fn tabs_unloaded_by_time_count_towards_the_limit() {
        let tabs = [
            tab_shown_minutes_ago(90),
            tab_shown_minutes_ago(1),
            tab_shown_minutes_ago(2),
        ];
        let settings = SettingsForUnloadingTabs {
            minutes_before_unloading_a_tab_not_shown: Some(60),
            maximum_tabs_with_a_loaded_page: Some(2),
        };
        assert_eq!(
            decide_with(&tabs, settings),
            [unloads(&tabs[0], ReasonForUnloadingTab::NotShownForAWhile)]
        );
    }

    #[test]
    fn each_setting_turns_off_with_none() {
        let tabs: Vec<_> = (0..30)
            .map(|minutes| tab_shown_minutes_ago(minutes * 10))
            .collect();
        let off = SettingsForUnloadingTabs {
            minutes_before_unloading_a_tab_not_shown: None,
            maximum_tabs_with_a_loaded_page: None,
        };
        assert_eq!(decide_with(&tabs, off), []);
        let only_the_limit = SettingsForUnloadingTabs {
            maximum_tabs_with_a_loaded_page: Some(25),
            ..off
        };
        assert_eq!(decide_with(&tabs, only_the_limit).len(), 5);
        let only_the_timer = SettingsForUnloadingTabs {
            minutes_before_unloading_a_tab_not_shown: Some(60),
            ..off
        };
        assert_eq!(decide_with(&tabs, only_the_timer).len(), 24);
    }

    #[test]
    fn the_answer_starts_with_the_tab_shown_longest_ago() {
        let tabs = [
            tab_shown_minutes_ago(70),
            tab_shown_minutes_ago(300),
            tab_shown_minutes_ago(100),
        ];
        let answer = decide(&tabs, HowShortMemoryIs::NotShort);
        let order: Vec<_> = answer.iter().map(|unload| unload.tab).collect();
        assert_eq!(order, [tabs[1].tab, tabs[2].tab, tabs[0].tab]);
    }
}
