//! `core/page`: what mods can ask of the website in a tab. They never see what is in
//! it, and no code of theirs runs there.

use super::{Caller, read_options, read_switch, read_tab_id};
use futures::channel::oneshot;
use gpui_shell::{HostError, HostModule};

const LONGEST_SEARCH: usize = 1_000;
/// WebKit allows more, but nobody could read that, or find the way back.
const SMALLEST_ZOOM: f64 = 0.25;
const LARGEST_ZOOM: f64 = 5.;

const TYPES_FOR_CORE_PAGE: &str = r#"
  // These work in clicks, and in the actions and events of a data mod, but not while
  // drawing. A tab that has gone, or whose page isn't loaded, has nothing to find.

  /**
   * Finds the next place with this text in a page, shows it and marks it. At the end it
   * goes on from the beginning. The answer is whether there is one.
   */
  export function findInPage(tabId: string, text: string, options?: {
    /** Finds the one before instead. Default: `false`. */
    backwards?: boolean,
    /** Default: `false`, so "web" finds "Web". */
    caseSensitive?: boolean,
  }): Promise<boolean>;
  /**
   * Makes everything in a page larger or smaller: from 0.25 to 5, and 1 is normal. It
   * stays for that tab until the browser quits. `Tab.zoom` says what it is now.
   */
  export function setPageZoom(tabId: string, zoom: number): void;
"#;

pub(super) fn make_core_page(caller: &Caller) -> HostModule {
    HostModule::new("core/page")
        .declarations(TYPES_FOR_CORE_PAGE)
        .async_function("findInPage", {
            let caller = caller.clone();
            move |arguments| {
                let tab = read_tab_id("findInPage", arguments, 0)?;
                let text = arguments.string(1)?.to_string();
                if text.chars().count() > LONGEST_SEARCH {
                    return Err(HostError::new(format!(
                        "findInPage() takes at most {LONGEST_SEARCH} characters"
                    )));
                }
                let names = ["backwards", "caseSensitive"];
                let [backwards, case] = read_options("findInPage", arguments, 2, names)?;
                let search = crate::browser::Search {
                    text,
                    backwards: read_switch("findInPage", "backwards", backwards)?.unwrap_or(false),
                    case_sensitive: read_switch("findInPage", "caseSensitive", case)?
                        .unwrap_or(false),
                };
                let (sender, found) = oneshot::channel();
                caller.request("findInPage", move |browser, _, _, _| {
                    browser.find_in_page(tab, search, sender);
                    Ok(())
                })?;
                // Dropped without an answer if there is no page, or it closed.
                Ok(async move { Ok(found.await.unwrap_or(false).into()) })
            }
        })
        .function("setPageZoom", {
            let caller = caller.clone();
            move |arguments| {
                let tab = read_tab_id("setPageZoom", arguments, 0)?;
                let zoom = arguments.number(1)?;
                if !(SMALLEST_ZOOM..=LARGEST_ZOOM).contains(&zoom) {
                    return Err(HostError::new(format!(
                        "setPageZoom() takes a number from {SMALLEST_ZOOM} to {LARGEST_ZOOM}, \
                         and 1 is normal, but got {zoom}"
                    )));
                }
                caller.request("setPageZoom", move |browser, _, _, cx| {
                    browser.set_page_zoom(tab, zoom, cx);
                    Ok(())
                })
            }
        })
}
