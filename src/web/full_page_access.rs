//! Full page access for debugging, in WebKit: runs an agent's script in the page's own world,
//! takes a picture of what the page shows, and has the page keep its console lines and errors.
//! Each asks the page itself where it is, because `WKWebView.URL` is already the new address
//! while the old page is still there. See
//! plans/44-elements-and-screenshots-of-pages-for-agents-plan.md.

use super::tools_of_pages::{AnswerOfPage, call_in_page_world};
use crate::browser::{
    AnswerOfScript, ConsoleLine, LONGEST_RESULT_OF_A_SCRIPT, LONGEST_WAIT_FOR_A_PAGE_TOOL,
    LaterAnswerOfScript, LaterPictureOfPage, OutcomeOfScript, PictureOfPage, ShownPartOfPage,
    THE_TAB_IS_LOADING, THE_TAB_WAS_NEVER_SHOWN, THE_TAB_WENT_TO_ANOTHER_SITE,
};
use block2::RcBlock;
use futures::channel::oneshot;
use objc2::{
    AnyThread as _, MainThreadOnly as _, Message as _, class, msg_send, rc::Retained,
    runtime::AnyObject, sel,
};
use objc2_app_kit::{NSBitmapImageFileType, NSBitmapImageRep, NSImage, NSScreen};
use objc2_foundation::{NSDictionary, NSError, NSNumber, NSObjectProtocol as _, NSString};
use objc2_web_kit::{
    WKContentWorld, WKSnapshotConfiguration, WKUserScript, WKUserScriptInjectionTime, WKWebView,
};
use serde::Deserialize;
use std::{
    cell::{Cell, RefCell},
    ptr,
};

const RUN: &str = include_str!("run_script_of_agent.js");
/// Where the agent's script goes in [`RUN`].
const PLACE_OF_SCRIPT: &str = "SCRIPT_OF_AGENT";
const KEEP_CONSOLE_LINES: &str = include_str!("keep_console_lines.js");
/// Where the sites go in [`KEEP_CONSOLE_LINES`], at its end.
const PLACE_OF_SITES: &str = "(SITES)";
const DESCRIBE_WHERE_THE_PAGE_IS: &str = "if (location.origin !== site) return 'MOVED'; \
     const page = document.documentElement; \
     return JSON.stringify({ address: location.href, shownPart: { \
       scrolledToX: scrollX, scrolledToY: scrollY, width: innerWidth, height: innerHeight, \
       widthOfPage: page?.scrollWidth ?? 0, heightOfPage: page?.scrollHeight ?? 0 } });";
/// In pixels. More costs an agent more than it helps.
const WIDEST_PICTURE: f64 = 1280.;

pub(super) fn run_script_at_site(
    page: &WKWebView,
    site: &str,
    script: &str,
) -> LaterAnswerOfScript {
    let (sender, receiver) = oneshot::channel();
    if let Err(problem) = check_that_it_is_one_function_body(script) {
        sender.send(Err(problem)).ok();
        return receiver;
    }
    let arguments = [
        ("site", site),
        (
            "longestWait",
            &*LONGEST_WAIT_FOR_A_PAGE_TOOL.as_millis().to_string(),
        ),
        ("longestResult", &*LONGEST_RESULT_OF_A_SCRIPT.to_string()),
    ];
    let body = RUN.replacen(PLACE_OF_SCRIPT, script, 1);
    call_in_page_world(page, &body, &arguments, move |answer| {
        sender.send(understand_answer_of_script(answer)).ok();
    });
    receiver
}

/// WebKit puts the text between `{` and `}`, so one such as `}); steal(); (() => {` would run
/// before [`RUN`] has looked where the page is. The constructor of functions refuses that. It
/// isn't asked in the page, because many websites forbid it there. Nothing of the script runs.
fn check_that_it_is_one_function_body(script: &str) -> Result<(), String> {
    let script = serde_json::to_string(script).map_err(|error| error.to_string())?;
    let check = format!(
        "try {{ new (async () => {{}}).constructor({script}); '' }} catch (problem) {{ String(problem) }}"
    );
    // SAFETY: WebKit always loads JavaScriptCore, which has this class. Both methods return an
    // object or nil, and this context has nothing in it but JavaScript itself.
    let problem: Option<Retained<NSString>> = unsafe {
        let context: Retained<AnyObject> = msg_send![class!(JSContext), new];
        let value: Option<Retained<AnyObject>> =
            msg_send![&*context, evaluateScript: &*NSString::from_str(&check)];
        value.and_then(|value| msg_send![&*value, toString])
    };
    match problem.map(|problem| problem.to_string()) {
        Some(problem) if problem.is_empty() => Ok(()),
        Some(problem) => Err(format!(
            "The script didn't run, because it isn't the body of a function: {problem}"
        )),
        None => Err("The script didn't run, because it couldn't be checked.".into()),
    }
}

#[derive(Deserialize)]
struct WhatTheScriptDid {
    outcome: HowItEnded,
    address: String,
    lines: Option<Vec<ConsoleLine>>,
}

#[derive(Deserialize)]
#[serde(tag = "how", rename_all = "camelCase")]
enum HowItEnded {
    /// As JSON.
    Returned {
        result: String,
    },
    Threw {
        message: String,
        stack: String,
    },
    ReturnedTooMuch,
    TookTooLong,
}

fn understand_answer_of_script(answer: AnswerOfPage) -> Result<AnswerOfScript, String> {
    const MAKES_NO_SENSE: &str = "the page's answer makes no sense";
    let text = match answer {
        AnswerOfPage::Text(text) if text == "MOVED" => {
            return Err(THE_TAB_WENT_TO_ANOTHER_SITE.into());
        }
        AnswerOfPage::Text(text) => text,
        AnswerOfPage::Nothing => return Err(MAKES_NO_SENSE.into()),
        AnswerOfPage::Failed => {
            return Err("the page went away before the script had finished".into());
        }
    };
    let did: WhatTheScriptDid = serde_json::from_str(&text).map_err(|_| MAKES_NO_SENSE)?;
    let outcome = match did.outcome {
        HowItEnded::Returned { result } => {
            OutcomeOfScript::Returned(serde_json::from_str(&result).map_err(|_| MAKES_NO_SENSE)?)
        }
        HowItEnded::Threw { message, stack } => OutcomeOfScript::Threw { message, stack },
        HowItEnded::ReturnedTooMuch => OutcomeOfScript::ReturnedTooMuch,
        HowItEnded::TookTooLong => OutcomeOfScript::TookTooLong,
    };
    Ok(AnswerOfScript {
        outcome,
        address: did.address,
        console_lines_and_errors: did.lines,
    })
}

#[derive(Deserialize)]
#[serde(rename_all = "camelCase")]
struct WhereThePageIs {
    address: String,
    shown_part: ShownPartOfPage,
}

fn ask_where_the_page_is(
    page: &WKWebView,
    site: &str,
    when_done: impl FnOnce(Result<WhereThePageIs, String>) + 'static,
) {
    call_in_page_world(
        page,
        DESCRIBE_WHERE_THE_PAGE_IS,
        &[("site", site)],
        move |answer| {
            when_done(match answer {
                AnswerOfPage::Text(text) if text == "MOVED" => {
                    Err(THE_TAB_WENT_TO_ANOTHER_SITE.into())
                }
                AnswerOfPage::Text(text) => serde_json::from_str(&text)
                    .map_err(|_| "the page's answer makes no sense".into()),
                AnswerOfPage::Nothing | AnswerOfPage::Failed => {
                    Err("the page went away before the picture was taken".into())
                }
            });
        },
    );
}

/// While another page loads, WebKit's picture is of the page before, or white. So this refuses
/// then, and throws the picture away unless the page says the same before and after it.
pub(super) fn take_picture_at_site(page: &WKWebView, site: &str) -> LaterPictureOfPage {
    let (sender, receiver) = oneshot::channel();
    let give = move |picture: Result<PictureOfPage, String>| {
        sender.send(picture).ok();
    };
    let can_not_be_taken = find_why_no_picture_can_be_taken(page);
    if let Some(problem) = can_not_be_taken {
        give(Err(problem.into()));
        return receiver;
    }
    let (page_of_snapshot, site_after) = (page.retain(), site.to_string());
    ask_where_the_page_is(page, site, move |before| {
        let before = match before {
            Ok(before) => before,
            Err(problem) => return give(Err(problem)),
        };
        let page = page_of_snapshot.clone();
        take_snapshot(&page_of_snapshot, move |snapshot| {
            let snapshot = match snapshot {
                Ok(snapshot) => snapshot,
                Err(problem) => return give(Err(problem)),
            };
            if let Some(problem) = find_why_no_picture_can_be_taken(&page) {
                return give(Err(problem.into()));
            }
            ask_where_the_page_is(&page, &site_after, move |after| {
                give(match after {
                    Ok(after) if after.address == before.address => {
                        write_picture_as_png(&snapshot, after.shown_part)
                    }
                    Ok(_) => Err("The page changed while the picture was taken. Try again.".into()),
                    Err(problem) => Err(problem),
                });
            });
        });
    });
    receiver
}

fn find_why_no_picture_can_be_taken(page: &WKWebView) -> Option<&'static str> {
    // SAFETY: We are on the main thread.
    if unsafe { page.isLoading() } {
        return Some(THE_TAB_IS_LOADING);
    }
    let size = page.frame().size;
    (size.width < 1. || size.height < 1.).then_some(THE_TAB_WAS_NEVER_SHOWN)
}

fn take_snapshot(
    page: &WKWebView,
    when_done: impl FnOnce(Result<Retained<NSImage>, String>) + 'static,
) {
    let when_done = Cell::new(Some(when_done));
    let block = RcBlock::new(move |picture: *mut NSImage, _: *mut NSError| {
        // SAFETY: WebKit gives an image that lives until this returns, or null.
        let picture = unsafe { Retained::retain(picture) };
        if let Some(when_done) = when_done.take() {
            when_done(picture.ok_or_else(|| "WebKit couldn't take a picture of the page".into()));
        }
    });
    // In points. The picture has that times the scale of the screen in pixels, also of a page
    // that is narrower, which would be enlarged.
    let scale = match page.window() {
        Some(window) => window.backingScaleFactor(),
        None => NSScreen::mainScreen(page.mtm()).map_or(1., |screen| screen.backingScaleFactor()),
    };
    let width = page.frame().size.width.min(WIDEST_PICTURE) / scale;
    // SAFETY: We are on the main thread.
    unsafe {
        let configuration = WKSnapshotConfiguration::new(page.mtm());
        configuration.setSnapshotWidth(Some(&NSNumber::new_f64(width)));
        page.takeSnapshotWithConfiguration_completionHandler(Some(&configuration), &block);
    }
}

/// For a page of 0 x 0, WebKit gives an image with nothing in it, and no error.
fn write_picture_as_png(
    picture: &NSImage,
    shown_part: ShownPartOfPage,
) -> Result<PictureOfPage, String> {
    const NO_PICTURE: &str = "WebKit gave an empty picture of the page";
    // SAFETY: A null rectangle means the whole picture, and the properties are an empty
    // dictionary.
    let (bitmap, png) = unsafe {
        let image = picture.CGImageForProposedRect_context_hints(ptr::null_mut(), None, None);
        let bitmap = NSBitmapImageRep::initWithCGImage(
            NSBitmapImageRep::alloc(),
            &*image.ok_or(NO_PICTURE)?,
        );
        let png = bitmap
            .representationUsingType_properties(NSBitmapImageFileType::PNG, &NSDictionary::new());
        (bitmap, png.ok_or(NO_PICTURE)?)
    };
    Ok(PictureOfPage {
        png: png.to_vec(),
        width: bitmap.pixelsWide().try_into().unwrap_or_default(),
        height: bitmap.pixelsHigh().try_into().unwrap_or_default(),
        shown_part,
    })
}

/// The script of one page that keeps its console lines, while it is there.
#[derive(Default)]
pub(super) struct KeeperOfConsoleLines {
    script: RefCell<Option<Retained<WKUserScript>>>,
}

impl KeeperOfConsoleLines {
    /// From the next time the page loads one of these sites. A page that this page opened has
    /// the same scripts, so it keeps its lines too, at the same sites, where nobody asks for
    /// them without access to its own tab.
    pub fn keep_at_sites(&self, page: &WKWebView, sites: &[String]) {
        // SAFETY: We are on the main thread, and the removing method takes a WKUserScript.
        unsafe {
            let controller = page.configuration().userContentController();
            if let Some(script) = self.script.take() {
                // Not in Apple's headers, so it is checked first. The public one removes every
                // script, also those of site mods. Without it, the lines are kept until the tab
                // closes, and still nobody may ask for them.
                if controller.respondsToSelector(sel!(_removeUserScript:)) {
                    let _: () = msg_send![&*controller, _removeUserScript: &*script];
                }
            }
            if sites.is_empty() {
                return;
            }
            let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
                WKUserScript::alloc(page.mtm()),
                &NSString::from_str(&write_script_that_keeps_console_lines(sites)),
                WKUserScriptInjectionTime::AtDocumentStart,
                true,
                &WKContentWorld::pageWorld(page.mtm()),
            );
            controller.addUserScript(&script);
            self.script.replace(Some(script));
        }
    }
}

fn write_script_that_keeps_console_lines(sites: &[String]) -> String {
    let sites = serde_json::to_string(sites).unwrap_or_else(|_| "[]".into());
    KEEP_CONSOLE_LINES.replacen(PLACE_OF_SITES, &format!("({sites})"), 1)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    #[test]
    fn only_the_body_of_one_function_runs() {
        for body in [
            "",
            "return 1",
            "return await fetch('/x').then((answer) => answer.text())",
            "for await (const x of y) {} // the end",
            "const { a, ...rest } = b; function location() {} return `${a}`",
            "return document.title;\n/* } */",
        ] {
            assert_eq!(check_that_it_is_one_function_body(body), Ok(()), "{body}");
        }
        for hostile in [
            "}); steal(); (async function () {",
            "}; steal(); async function other() {",
            "} steal(); {",
            "}, steal(), async () => {",
            "/*",
            "`",
            "}",
            "return (",
            "import x from 'y'",
        ] {
            let problem = check_that_it_is_one_function_body(hostile).unwrap_err();
            assert!(problem.contains("SyntaxError"), "{hostile}: {problem}");
        }
    }

    #[test]
    fn the_scripts_have_one_place_for_what_is_put_in() {
        assert_eq!(RUN.matches(PLACE_OF_SCRIPT).count(), 1);
        let script = write_script_that_keeps_console_lines(&["https://a.example".into()]);
        assert!(
            script.trim_end().ends_with(r#"})(["https://a.example"]);"#),
            "{script}"
        );
    }

    #[test]
    fn what_the_page_answered_is_understood_or_refused() {
        let answer = |outcome: serde_json::Value| {
            let text = json!({ "outcome": outcome, "address": "https://a.example/x", "lines": [
                { "time": "2026-12-30T10:00:00.000Z", "kind": "log", "text": "hello" }
            ] });
            understand_answer_of_script(AnswerOfPage::Text(text.to_string()))
        };
        let returned =
            answer(json!({ "how": "returned", "result": "{\"a\":[1.5,null]}" })).unwrap();
        assert_eq!(
            returned.outcome,
            OutcomeOfScript::Returned(json!({ "a": [1.5, null] }))
        );
        assert_eq!(returned.address, "https://a.example/x");
        assert_eq!(returned.console_lines_and_errors.unwrap()[0].text, "hello");
        let threw = answer(json!({ "how": "threw", "message": "TypeError: no", "stack": "at" }));
        let expected = OutcomeOfScript::Threw {
            message: "TypeError: no".into(),
            stack: "at".into(),
        };
        assert_eq!(threw.unwrap().outcome, expected);
        assert_eq!(
            answer(json!({ "how": "tookTooLong" })).unwrap().outcome,
            OutcomeOfScript::TookTooLong
        );
        assert!(answer(json!({ "how": "returned", "result": "{" })).is_err());
        assert!(answer(json!({ "how": "something else" })).is_err());
        let moved = understand_answer_of_script(AnswerOfPage::Text("MOVED".into()));
        assert_eq!(moved, Err(THE_TAB_WENT_TO_ANOTHER_SITE.into()));
        assert!(
            understand_answer_of_script(AnswerOfPage::Failed)
                .unwrap_err()
                .contains("went away")
        );
        assert!(understand_answer_of_script(AnswerOfPage::Nothing).is_err());
    }
}
