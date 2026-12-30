//! `core/page`: finding, colouring and scrolling to text in a page. The three know nothing
//! about each other, and a mod combines them.

use super::{BUSY, Caller, read_options, read_switch, read_types_inside_module, understand_tab_id};
use crate::{
    browser::{Browser, FoundText, HighlightColor, TextHighlight, TextRange, TextSearch},
    mod_finder::{ModKind, PermissionOfMod},
    tabs::TabId,
    theme::{Color, Theme},
};
use futures::channel::oneshot;
use gpui::Context;
use gpui_shell::{HostArguments, HostError, HostModule, HostObject, HostValue, with_current_app};

const USUAL_LIMIT: usize = 1000;
const USUAL_COLOR: &str = "highlight";

const TYPES_FOR_CORE_PAGE: &str = include_str!("../../types/core-page.d.ts");

pub(super) fn make_core_page(caller: Caller) -> HostModule {
    HostModule::new("core/page")
        .declarations(read_types_inside_module(TYPES_FOR_CORE_PAGE))
        .async_function("findInPage", {
            let caller = caller.clone();
            move |arguments| {
                caller.refuse_while_only_reading("findInPage")?;
                caller.refuse_without(PermissionOfMod::ReadTextOfPages, "findInPage")?;
                let (tab, search) = read_search(arguments)?;
                let found = caller.find_text(tab, search)?;
                Ok(async move {
                    let found = found.await;
                    let found = found.map_err(|_| HostError::new("the browser is closing"))?;
                    let found = found.map_err(|problem| {
                        HostError::new(format!("findInPage() failed: {problem}"))
                    })?;
                    Ok(plain_found_text(found))
                })
            }
        })
        .function("highlightRanges", {
            let caller = caller.clone();
            move |arguments| {
                const NAME: &str = "highlightRanges";
                let names = ["tabId", "highlightName", "ranges", "themeColor"];
                let [tab, name, ranges, color] = read_options(NAME, arguments, 0, names)?;
                let tab = understand_tab_id(NAME, needed(NAME, "tabId", tab)?)?;
                let name = read_text(NAME, "highlightName", name)?;
                let ranges = needed(NAME, "ranges", ranges)?;
                let ranges = ranges.as_array().ok_or_else(|| {
                    HostError::new(format!(
                        "`ranges` of {NAME}() is a list, but got {}",
                        ranges.describe()
                    ))
                })?;
                let ranges: Result<Vec<_>, _> =
                    ranges.iter().map(|range| read_range(NAME, range)).collect();
                let color = match color {
                    None | Some(HostValue::Null) => USUAL_COLOR.into(),
                    color => read_text(NAME, "themeColor", color)?,
                };
                let highlight = TextHighlight {
                    owner: caller.owner_of_highlights(),
                    name,
                    ranges: ranges?,
                    color: caller.find_highlight_color(&color)?,
                };
                caller.refuse_while_only_reading(NAME)?;
                if caller.calling_mod.kind == ModKind::View && !caller.remove_highlights_at_end()? {
                    return Ok(HostValue::Null);
                }
                caller.request(NAME, move |browser, _, _, _| {
                    browser.highlight_text(tab, &highlight);
                    Ok(())
                })
            }
        })
        .function("scrollToRange", move |arguments| {
            const NAME: &str = "scrollToRange";
            let [tab, range] = read_options(NAME, arguments, 0, ["tabId", "range"])?;
            let tab = understand_tab_id(NAME, needed(NAME, "tabId", tab)?)?;
            let range = read_range(NAME, needed(NAME, "range", range)?)?;
            caller.request(NAME, move |browser, _, _, _| {
                browser.scroll_to_text(tab, &range);
                Ok(())
            })
        })
}

/// Every colour that a highlight can have.
pub fn list_highlight_colors(theme: &Theme) -> Vec<HighlightColor> {
    let colors = theme.colors().list_with_names();
    let describe = |(name, color): (&str, Color)| HighlightColor {
        name: name.into(),
        background: color.to_string(),
        text: color.text_on_it().to_string(),
    };
    colors.map(describe).collect()
}

impl Caller {
    fn find_text(
        &self,
        tab: TabId,
        search: TextSearch,
    ) -> Result<oneshot::Receiver<Result<FoundText, String>>, HostError> {
        let (sender, receiver) = oneshot::channel();
        let browser = self.browser.clone();
        // After what the mod asked for before, such as another address.
        let asked = with_current_app(|cx| {
            cx.defer(move |cx| {
                let found = browser.update(cx, |browser, cx| browser.find_text(tab, &search, cx));
                let Ok(found) = found else {
                    return;
                };
                cx.background_executor()
                    .spawn(async move {
                        if let Ok(found) = found.await {
                            // Fails only if the mod has gone.
                            sender.send(found).ok();
                        }
                    })
                    .detach();
            });
        });
        asked.map(|_| receiver).ok_or_else(|| HostError::new(BUSY))
    }

    /// A view mod that loads again is another owner, or the old one could remove what the
    /// new one has coloured.
    fn owner_of_highlights(&self) -> String {
        match self.calling_mod.kind {
            ModKind::View => format!("{} {}", self.calling_mod.id, self.calling_mod.version()),
            _ => self.calling_mod.id.to_string(),
        }
    }

    /// Returns whether the mod still runs.
    fn remove_highlights_at_end(&self) -> Result<bool, HostError> {
        let Some(stopped) = self.calling_mod.when_it_stops() else {
            return Ok(false);
        };
        if self.removes_highlights_at_end.replace(true) {
            return Ok(true);
        }
        let (browser, owner) = (self.browser.clone(), self.owner_of_highlights());
        let spawned = with_current_app(|cx| {
            cx.spawn(async move |cx| {
                stopped.await;
                let remove = |browser: &mut Browser, _: &mut Context<Browser>| {
                    browser.remove_highlights_of(&owner);
                };
                // Fails only if the window has closed.
                browser.update(cx, remove).ok();
            })
            .detach();
        });
        spawned.map(|_| true).ok_or_else(|| HostError::new(BUSY))
    }

    fn find_highlight_color(&self, name: &str) -> Result<HighlightColor, HostError> {
        let colors = with_current_app(|cx| {
            let theme = self.theme.upgrade();
            theme.map(|theme| list_highlight_colors(theme.read(cx)))
        });
        let colors = colors.ok_or_else(|| HostError::new(BUSY))?;
        let colors = colors.ok_or_else(|| HostError::new("the browser is closing"))?;
        let names: Vec<_> = colors.iter().map(|color| color.name.clone()).collect();
        let found = colors.into_iter().find(|color| color.name == name);
        found.ok_or_else(|| {
            HostError::new(format!(
                "the theme has no colour {name:?}. It has: {}",
                names.join(", ")
            ))
        })
    }
}

fn read_search(arguments: &HostArguments) -> Result<(TabId, TextSearch), HostError> {
    const NAME: &str = "findInPage";
    let [
        tab,
        text,
        match_case,
        whole_words,
        ignore_accents,
        pattern,
        limit,
    ] = read_options(
        NAME,
        arguments,
        0,
        [
            "tabId",
            "text",
            "matchCase",
            "wholeWords",
            "ignoreAccents",
            "pattern",
            "limit",
        ],
    )?;
    let read = |name, option| -> Result<bool, HostError> {
        Ok(read_switch(NAME, name, option)?.unwrap_or(false))
    };
    let limit = match limit {
        None | Some(HostValue::Null) => USUAL_LIMIT,
        Some(limit) => read_whole_number(limit).ok_or_else(|| {
            HostError::new(format!(
                "`limit` of {NAME}() is a whole number, such as 1000, but got {}",
                limit.describe()
            ))
        })?,
    };
    let search = TextSearch {
        text: read_text(NAME, "text", text)?,
        match_case: read("matchCase", match_case)?,
        whole_words: read("wholeWords", whole_words)?,
        ignore_accents: read("ignoreAccents", ignore_accents)?,
        is_pattern: read("pattern", pattern)?,
        limit,
    };
    Ok((
        understand_tab_id(NAME, needed(NAME, "tabId", tab)?)?,
        search,
    ))
}

fn needed<'a>(
    function: &str,
    name: &str,
    option: Option<&'a HostValue>,
) -> Result<&'a HostValue, HostError> {
    option.ok_or_else(|| HostError::new(format!("{function}() needs `{name}`")))
}

fn read_text(function: &str, name: &str, option: Option<&HostValue>) -> Result<String, HostError> {
    let option = needed(function, name, option)?;
    option.as_str().map(Into::into).ok_or_else(|| {
        HostError::new(format!(
            "`{name}` of {function}() is text, but got {}",
            option.describe()
        ))
    })
}

fn read_whole_number(value: &HostValue) -> Option<usize> {
    match value {
        HostValue::Number(number) if number.fract() == 0. && (0. ..=1e15).contains(number) => {
            Some(*number as usize)
        }
        _ => None,
    }
}

fn read_range(function: &str, range: &HostValue) -> Result<TextRange, HostError> {
    let field = |name: &str| match range {
        HostValue::Object(fields) => {
            let found = fields.iter().find(|(known, _)| *known == name);
            found.map(|(_, value)| value)
        }
        _ => None,
    };
    if field("range").is_some() {
        return Err(HostError::new(format!(
            "{function}() needs a range, but got a whole match. Use its `range`"
        )));
    }
    let number = |name| field(name).and_then(read_whole_number);
    let frame = match field("frame") {
        None | Some(HostValue::Null) => Some(""),
        Some(frame) => frame.as_str(),
    };
    let text = field("text").and_then(|text| text.as_str());
    match (number("start"), number("end"), text, frame) {
        (Some(start), Some(end), Some(text), Some(frame)) if start < end => Ok(TextRange {
            start,
            end,
            text: text.into(),
            frame: frame.into(),
        }),
        _ => Err(HostError::new(format!(
            "a range of {function}() is like {{ start: 4, end: 10, text: \"needle\" }}, with \
             `end` after `start`, but got {}",
            super::to_json(range)
        ))),
    }
}

fn plain_found_text(found: FoundText) -> HostValue {
    let matches = found.matches.into_iter().map(|found| {
        let range = HostObject::new()
            .field("start", found.range.start as f64)
            .field("end", found.range.end as f64)
            .field("text", found.range.text);
        let range = match found.range.frame.is_empty() {
            true => range,
            false => range.field("frame", found.range.frame),
        };
        HostObject::new()
            .field("range", range)
            .field("before", found.before)
            .field("after", found.after)
            .into()
    });
    HostObject::new()
        .field("count", found.count as f64)
        .field("matches", matches.collect::<Vec<HostValue>>())
        .into()
}
