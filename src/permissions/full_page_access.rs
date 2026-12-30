//! Full page access for debugging: for one terminal, in one tab, on one site, for
//! [`HOW_LONG_FULL_PAGE_ACCESS_LASTS`]. With it, an agent runs any script in the page and takes
//! pictures of it. Kept only in memory, so it ends when the browser quits. The sites that a
//! terminal may use are something else, and never give this.

use super::{Permissions, TerminalOfConfig};
use crate::tabs::TabId;
use gpui::{App, Context};
use std::time::{Duration, SystemTime};
use url::Url;

pub const HOW_LONG_FULL_PAGE_ACCESS_LASTS: Duration = Duration::from_secs(15 * 60);

/// What the user allowed once. One whose time has passed counts for nothing, but is kept until
/// its tab closes, to say that its time ran out.
pub(super) struct FullPageAccess {
    terminal: TerminalOfConfig,
    tab: TabId,
    /// Scheme, host and port, such as `https://github.com`.
    site: String,
    until: SystemTime,
}

/// For the bar of a terminal.
#[derive(Clone, Debug, PartialEq)]
pub struct FullPageAccessOfTerminal {
    pub tab: TabId,
    pub site: String,
    pub time_left: Duration,
}

/// Whether a terminal has full page access to a tab at an address.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HasFullPageAccess {
    Until(SystemTime),
    /// It has it for this tab, but not at this address. It works again when the tab is back.
    OnlyWhenTheTabIsBackAt {
        site: String,
    },
    NoMoreBecauseTheTimeRanOut,
    No,
}

impl Permissions {
    /// The site of an address, such as `https://github.com:8443`, if a terminal may be given
    /// full access to it: the same rule as for a pattern. The error says why not.
    pub fn find_site_for_full_page_access(address: &str) -> Result<String, String> {
        let url = Url::parse(address).map_err(|_| "it isn't a whole address".to_string())?;
        let host = url
            .host_str()
            .filter(|_| matches!(url.scheme(), "http" | "https"));
        let host = host.ok_or("only websites can be")?;
        Self::check_pattern_for_terminal(&format!("{}://{host}/*", url.scheme()))?;
        Ok(url.origin().ascii_serialization())
    }

    /// Call this only for what the user chose, in the dialog the browser draws. Returns when it
    /// ends. `site` is from [`Self::find_site_for_full_page_access`].
    pub fn allow_full_page_access_for_debugging(
        &mut self,
        terminal: &TerminalOfConfig,
        tab: TabId,
        site: &str,
        cx: &mut Context<Self>,
    ) -> SystemTime {
        let until = self.clock.now(cx) + HOW_LONG_FULL_PAGE_ACCESS_LASTS;
        self.full_page_access
            .retain(|it| (&it.terminal, it.tab, it.site.as_str()) != (terminal, tab, site));
        self.full_page_access.push(FullPageAccess {
            terminal: terminal.clone(),
            tab,
            site: site.into(),
            until,
        });
        cx.notify();
        until
    }

    /// From the cross in the bar of a terminal. At once.
    pub fn end_full_page_access_of_terminal(
        &mut self,
        terminal: &TerminalOfConfig,
        tab: TabId,
        site: &str,
        cx: &mut Context<Self>,
    ) {
        self.full_page_access
            .retain(|it| (&it.terminal, it.tab, it.site.as_str()) != (terminal, tab, site));
        cx.notify();
    }

    /// Call this when the tab has closed.
    pub fn end_full_page_access_to_tab(&mut self, tab: TabId, cx: &mut Context<Self>) {
        let before = self.full_page_access.len();
        self.full_page_access.retain(|it| it.tab != tab);
        if self.full_page_access.len() != before {
            cx.notify();
        }
    }

    pub fn find_full_page_access(
        &self,
        terminal: &TerminalOfConfig,
        tab: TabId,
        address: &str,
        cx: &App,
    ) -> HasFullPageAccess {
        let now = self.clock.now(cx);
        let site = Url::parse(address).map(|url| url.origin().ascii_serialization());
        let of_tab = || {
            self.full_page_access
                .iter()
                .filter(|it| it.tab == tab && it.terminal == *terminal)
        };
        let here = of_tab().find(|it| site.as_ref() == Ok(&it.site));
        match here {
            Some(here) if here.until > now => return HasFullPageAccess::Until(here.until),
            Some(_) => return HasFullPageAccess::NoMoreBecauseTheTimeRanOut,
            None => {}
        }
        match of_tab().find(|it| it.until > now) {
            Some(elsewhere) => HasFullPageAccess::OnlyWhenTheTabIsBackAt {
                site: elsewhere.site.clone(),
            },
            None => HasFullPageAccess::No,
        }
    }

    /// In the order it was allowed. Not what has run out.
    pub fn list_full_page_access_of_terminal(
        &self,
        terminal: &TerminalOfConfig,
        cx: &App,
    ) -> Vec<FullPageAccessOfTerminal> {
        self.list_full_page_access_that_lasts(cx)
            .filter(|(it, _)| it.terminal == *terminal)
            .map(|(it, time_left)| FullPageAccessOfTerminal {
                tab: it.tab,
                site: it.site.clone(),
                time_left,
            })
            .collect()
    }

    /// Of every terminal: the tab, the site and the time left. Not what has run out.
    pub fn list_full_page_access_of_every_terminal(
        &self,
        cx: &App,
    ) -> Vec<FullPageAccessOfTerminal> {
        self.list_full_page_access_that_lasts(cx)
            .map(|(it, time_left)| FullPageAccessOfTerminal {
                tab: it.tab,
                site: it.site.clone(),
                time_left,
            })
            .collect()
    }

    fn list_full_page_access_that_lasts(
        &self,
        cx: &App,
    ) -> impl Iterator<Item = (&FullPageAccess, Duration)> {
        let now = self.clock.now(cx);
        self.full_page_access.iter().filter_map(move |it| {
            let time_left = it
                .until
                .duration_since(now)
                .ok()
                .filter(|left| !left.is_zero())?;
            Some((it, time_left))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        permissions::{HowLong, NAME_OF_THE_FILE_OF_PERMISSIONS},
        temporary_folder::TemporaryFolder,
    };
    use gpui::TestAppContext;

    fn terminal(terminal_id: &str) -> TerminalOfConfig {
        TerminalOfConfig {
            config: "work".into(),
            terminal_id: terminal_id.into(),
        }
    }

    #[test]
    fn only_one_website_over_https_or_this_mac_can_be_asked_for() {
        for (address, site) in [
            ("https://github.com/a/b?token=1#c", "https://github.com"),
            ("https://github.com:8443/", "https://github.com:8443"),
            ("https://GitHub.com:443/", "https://github.com"),
            ("http://localhost:3000/x", "http://localhost:3000"),
            ("http://127.0.0.1/", "http://127.0.0.1"),
            ("https://localhost/", "https://localhost"),
            (
                &*format!("https://github.com/{}", "a".repeat(1000)),
                "https://github.com",
            ),
        ] {
            assert_eq!(
                Permissions::find_site_for_full_page_access(address),
                Ok(site.into())
            );
        }
        for (address, why) in [
            ("http://example.com/", "only allowed for localhost"),
            ("https://intranet/", "many people"),
            ("file:///etc/passwd", "only websites"),
            ("mod://bookmarks-page", "only websites"),
            ("about:blank", "only websites"),
            ("data:text/html,x", "only websites"),
            ("blob:https://github.com/x", "only websites"),
            ("", "whole address"),
        ] {
            let error = Permissions::find_site_for_full_page_access(address).unwrap_err();
            assert!(error.contains(why), "{address}: {error}");
        }
    }

    #[gpui::test]
    fn it_is_for_one_terminal_one_tab_and_one_site_for_15_minutes_only_in_memory(
        cx: &mut TestAppContext,
    ) {
        let folder = TemporaryFolder::new();
        let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
        let (main, other) = (terminal("main"), terminal("other"));
        let (tab, other_tab) = (TabId::new(), TabId::new());
        let find =
            |terminal: &TerminalOfConfig, tab: TabId, address: &str, cx: &mut TestAppContext| {
                cx.read(|cx| {
                    permissions
                        .read(cx)
                        .find_full_page_access(terminal, tab, address, cx)
                })
            };
        let pull = "https://github.com/a/b/pull/1?x#y";
        use HasFullPageAccess::{No, NoMoreBecauseTheTimeRanOut, OnlyWhenTheTabIsBackAt, Until};
        // A site that the terminal may use gives none.
        permissions.update(cx, |permissions, cx| {
            let pattern = Permissions::check_pattern_for_terminal("https://github.com/*").unwrap();
            permissions.allow_site_for_terminal(&main, &pattern, HowLong::Always, cx);
        });
        assert_eq!(find(&main, tab, pull, cx), No);
        let written = folder.read(NAME_OF_THE_FILE_OF_PERMISSIONS);

        let until = permissions.update(cx, |permissions, cx| {
            permissions.allow_full_page_access_for_debugging(&main, tab, "https://github.com", cx)
        });
        assert_eq!(find(&main, tab, pull, cx), Until(until));
        assert_eq!(find(&other, tab, pull, cx), No);
        assert_eq!(find(&main, other_tab, pull, cx), No);
        for elsewhere in [
            "https://gist.github.com/",
            "http://github.com/",
            "https://github.com:444/",
            "about:blank",
            "",
        ] {
            let expected = OnlyWhenTheTabIsBackAt {
                site: "https://github.com".into(),
            };
            assert_eq!(find(&main, tab, elsewhere, cx), expected, "{elsewhere}");
        }
        let listed = cx.read(|cx| {
            permissions
                .read(cx)
                .list_full_page_access_of_terminal(&main, cx)
        });
        let expected = FullPageAccessOfTerminal {
            tab,
            site: "https://github.com".into(),
            time_left: HOW_LONG_FULL_PAGE_ACCESS_LASTS,
        };
        assert_eq!(listed, [expected]);
        assert!(
            cx.read(|cx| permissions
                .read(cx)
                .list_full_page_access_of_terminal(&other, cx))
                .is_empty()
        );
        // Nothing of it in the file, and a restart forgets it.
        assert_eq!(folder.read(NAME_OF_THE_FILE_OF_PERMISSIONS), written);
        let again = cx.update(|cx| Permissions::open(folder.path(), cx));
        assert_eq!(
            cx.read(|cx| again.read(cx).find_full_page_access(&main, tab, pull, cx)),
            No
        );

        cx.executor()
            .advance_clock(HOW_LONG_FULL_PAGE_ACCESS_LASTS - Duration::from_secs(1));
        assert_eq!(find(&main, tab, pull, cx), Until(until));
        cx.executor().advance_clock(Duration::from_secs(1));
        assert_eq!(find(&main, tab, pull, cx), NoMoreBecauseTheTimeRanOut);
        assert_eq!(find(&main, tab, "https://example.com/", cx), No);
        assert!(
            cx.read(|cx| permissions
                .read(cx)
                .list_full_page_access_of_every_terminal(cx))
                .is_empty()
        );
    }

    #[gpui::test]
    fn it_ends_with_the_cross_and_when_the_tab_closes(cx: &mut TestAppContext) {
        let folder = TemporaryFolder::new();
        let permissions = cx.update(|cx| Permissions::open(folder.path(), cx));
        let main = terminal("main");
        let (one, two) = (TabId::new(), TabId::new());
        let site = "https://github.com";
        permissions.update(cx, |permissions, cx| {
            for tab in [one, two] {
                permissions.allow_full_page_access_for_debugging(&main, tab, site, cx);
            }
            permissions.end_full_page_access_of_terminal(&main, one, site, cx);
            assert_eq!(
                permissions.find_full_page_access(&main, one, site, cx),
                HasFullPageAccess::No
            );
            assert!(matches!(
                permissions.find_full_page_access(&main, two, site, cx),
                HasFullPageAccess::Until(_)
            ));
            permissions.end_full_page_access_to_tab(two, cx);
            assert_eq!(
                permissions.find_full_page_access(&main, two, site, cx),
                HasFullPageAccess::No
            );
        });
    }
}
