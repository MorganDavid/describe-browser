//! Finds, colours and scrolls to text in pages, with a script of the browser itself. It isn't
//! a site mod, so it also runs where those may not. It runs in every frame, because the page
//! can't look into a frame of another website.

use super::PageObserver;
use crate::browser::{FoundText, HighlightColor, TextHighlight, TextMatch, TextRange, TextSearch};
use block2::RcBlock;
use futures::channel::oneshot;
use objc2::{
    MainThreadMarker, MainThreadOnly, define_class, msg_send,
    rc::Retained,
    runtime::{AnyObject, NSObject, NSObjectProtocol, ProtocolObject},
};
use objc2_foundation::{NSError, NSString, ns_string};
use objc2_web_kit::{
    WKContentWorld, WKFrameInfo, WKScriptMessage, WKScriptMessageHandler, WKUserContentController,
    WKUserScript, WKUserScriptInjectionTime, WKWebView, WKWebViewConfiguration,
};
use serde::{Deserialize, Serialize};
use std::{cell::RefCell, collections::HashSet, ptr, rc::Rc};

const SCRIPT: &str = include_str!("text_in_page.js");

/// Lets the script into the pages of this configuration. Call this once for each. Pages that
/// a page opens have it already.
pub(super) fn let_text_script_into_pages_of(
    configuration: &WKWebViewConfiguration,
    main_thread: MainThreadMarker,
) {
    let world = find_world(main_thread);
    // SAFETY: We are on the main thread.
    unsafe {
        let script = WKUserScript::initWithSource_injectionTime_forMainFrameOnly_inContentWorld(
            WKUserScript::alloc(main_thread),
            &NSString::from_str(SCRIPT),
            WKUserScriptInjectionTime::AtDocumentStart,
            false,
            &world,
        );
        let controller = configuration.userContentController();
        controller.addUserScript(&script);
        controller.addScriptMessageHandler_contentWorld_name(
            ProtocolObject::from_ref(&*MessageHandler::new(main_thread)),
            &world,
            ns_string!("frameOpened"),
        );
    }
}

/// Scripts in another world, such as those of the website, can't reach ours.
fn find_world(main_thread: MainThreadMarker) -> Retained<WKContentWorld> {
    // SAFETY: We are on the main thread.
    unsafe { WKContentWorld::worldWithName(ns_string!("text in page"), main_thread) }
}

define_class!(
    /// Hears of every frame that opens. WebKit keeps it alive.
    // SAFETY: NSObject has no subclassing requirements, and this type doesn't implement
    // `Drop`.
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    struct MessageHandler;

    unsafe impl NSObjectProtocol for MessageHandler {}

    // SAFETY: WebKit calls this on the main thread.
    #[allow(non_snake_case)]
    unsafe impl WKScriptMessageHandler for MessageHandler {
        #[unsafe(method(userContentController:didReceiveScriptMessage:))]
        fn userContentController_didReceiveScriptMessage(
            &self,
            _controller: &WKUserContentController,
            message: &WKScriptMessage,
        ) {
            let delegate =
                unsafe { message.webView() }.and_then(|page| unsafe { page.navigationDelegate() });
            let Some(delegate) = delegate else {
                return; // The page has closed.
            };
            let observer: &AnyObject = (*delegate).as_ref();
            if let Some(observer) = observer.downcast_ref::<PageObserver>() {
                let frame = unsafe { message.frameInfo() };
                observer.text_in_page().frames.borrow_mut().push(frame);
            }
        }
    }
);

impl MessageHandler {
    fn new(main_thread: MainThreadMarker) -> Retained<Self> {
        let handler = Self::alloc(main_thread).set_ivars(());
        // SAFETY: This is NSObject's initializer.
        unsafe { msg_send![super(handler), init] }
    }
}

/// What one frame found.
#[derive(Deserialize)]
#[serde(untagged)]
enum AnswerOfFrame {
    Found {
        /// Different for each document.
        id: String,
        frame: String,
        count: usize,
        matches: Vec<TextMatch>,
    },
    Refused {
        problem: String,
    },
}

/// One page, with the frames in it.
#[derive(Default)]
pub(super) struct TextInPage {
    /// Without the page itself. Some may have gone, or be here twice, because WebKit doesn't
    /// say when a frame closes.
    frames: Rc<RefCell<Vec<Retained<WKFrameInfo>>>>,
}

impl TextInPage {
    /// Call this when the page is another one.
    pub fn forget_frames(&self) {
        self.frames.borrow_mut().clear();
    }

    /// The answer comes when every frame has answered.
    pub fn find(
        &self,
        page: &WKWebView,
        search: &TextSearch,
    ) -> oneshot::Receiver<Result<FoundText, String>> {
        let (sender, receiver) = oneshot::channel();
        let asked: Vec<_> = self.frames.borrow().iter().cloned().collect();
        let search_of_frames = Rc::new(RefCell::new(Some(SearchOfFrames {
            answers: (0..=asked.len()).map(|_| None).collect(),
            unanswered: asked.len() + 1,
            limit: search.limit,
            sender,
        })));
        let frames = [None]
            .into_iter()
            .chain(asked.iter().map(|frame| Some(&**frame)));
        for (place, frame) in frames.enumerate() {
            let search_of_frames = search_of_frames.clone();
            let known_frames = self.frames.clone();
            let asked = asked.clone();
            let code = write_call("find", search, true);
            run_in_frame(page, frame, &code, move |answer| {
                let answer = answer.and_then(|answer| serde_json::from_str(&answer).ok());
                let mut search = search_of_frames.borrow_mut();
                let Some(searching) = search.as_mut() else {
                    return;
                };
                searching.answers[place] = answer;
                searching.unanswered -= 1;
                if searching.unanswered == 0
                    && let Some(done) = search.take()
                {
                    let gone = done.finish();
                    let is_gone = |frame: &Retained<WKFrameInfo>| {
                        let place = asked.iter().position(|asked| ptr::eq(&**asked, &**frame));
                        place.is_some_and(|place| gone.contains(&(place + 1)))
                    };
                    known_frames.borrow_mut().retain(|frame| !is_gone(frame));
                }
            });
        }
        receiver
    }

    pub fn highlight(&self, page: &WKWebView, highlight: &TextHighlight) {
        self.run_everywhere(page, "highlight", highlight);
    }

    pub fn remove_highlights_of(&self, page: &WKWebView, owner: &str) {
        #[derive(Serialize)]
        struct Request<'a> {
            owner: &'a str,
        }
        self.run_everywhere(page, "removeHighlightsOf", &Request { owner });
    }

    pub fn recolor_highlights(&self, page: &WKWebView, colors: &[HighlightColor]) {
        #[derive(Serialize)]
        struct Request<'a> {
            colors: &'a [HighlightColor],
        }
        self.run_everywhere(page, "recolor", &Request { colors });
    }

    pub fn scroll_to(&self, page: &WKWebView, range: &TextRange) {
        #[derive(Serialize)]
        struct Request<'a> {
            range: &'a TextRange,
        }
        self.run_everywhere(page, "scrollToRange", &Request { range });
    }

    fn run_everywhere(&self, page: &WKWebView, function: &str, request: &impl Serialize) {
        let code = write_call(function, request, false);
        run_in_frame(page, None, &code, |_| {});
        for frame in self.frames.borrow().iter() {
            run_in_frame(page, Some(frame), &code, |_| {});
        }
    }
}

/// A search that some frames haven't answered yet.
struct SearchOfFrames {
    /// The page is first. `None` if it has gone, or has no text.
    answers: Vec<Option<AnswerOfFrame>>,
    unanswered: usize,
    limit: usize,
    sender: oneshot::Sender<Result<FoundText, String>>,
}

impl SearchOfFrames {
    /// Adds everything up. Returns which frames are no use any more.
    fn finish(self) -> HashSet<usize> {
        let mut gone = HashSet::new();
        let mut known = HashSet::new();
        let mut found = Vec::new();
        for (place, answer) in self.answers.into_iter().enumerate() {
            match answer {
                Some(AnswerOfFrame::Refused { problem }) => {
                    // Every frame says the same. Fails only if nobody waits any more.
                    self.sender.send(Err(problem)).ok();
                    return HashSet::new();
                }
                Some(AnswerOfFrame::Found {
                    id,
                    frame,
                    count,
                    matches,
                }) if known.insert(id.clone()) => found.push((frame, count, matches)),
                _ => {
                    gone.insert(place);
                }
            }
        }
        found.sort_by_key(|(frame, ..)| read_path(frame));
        let mut all = FoundText::default();
        for (_, count, matches) in found {
            all.count += count;
            all.matches.extend(matches);
        }
        all.matches.truncate(self.limit);
        self.sender.send(Ok(all)).ok();
        gone
    }
}

/// So that frame 10 comes after frame 9, and the page before both.
fn read_path(frame: &str) -> Vec<usize> {
    frame
        .split('.')
        .filter_map(|place| place.parse().ok())
        .collect()
}

/// The script isn't there if this isn't a website, such as a picture. Then this does nothing.
fn write_call(function: &str, request: &impl Serialize, returns_something: bool) -> String {
    let request = serde_json::to_string(request).expect("these are plain data");
    match returns_something {
        true => format!("JSON.stringify(globalThis.textInPage?.{function}({request}))"),
        false => format!("globalThis.textInPage?.{function}({request}); null"),
    }
}

/// Without a frame, it runs in the page itself. `when_done` gets `None` if there is no text,
/// such as when the frame has gone.
fn run_in_frame(
    page: &WKWebView,
    frame: Option<&WKFrameInfo>,
    code: &str,
    when_done: impl Fn(Option<String>) + 'static,
) {
    let when_done = RcBlock::new(move |result: *mut AnyObject, _: *mut NSError| {
        // SAFETY: WebKit gives an object that lives until this returns, or null.
        let result = unsafe { result.as_ref() };
        let text = result.and_then(|result| result.downcast_ref::<NSString>());
        when_done(text.map(|text| text.to_string()));
    });
    // SAFETY: We are on the main thread.
    unsafe {
        page.evaluateJavaScript_inFrame_inContentWorld_completionHandler(
            &NSString::from_str(code),
            frame,
            &find_world(page.mtm()),
            Some(&when_done),
        );
    }
}

/// Whether there is nothing to see, and no script that could still show something. `false` if
/// nobody can say.
pub(super) fn ask_whether_page_is_empty(page: &WKWebView, when_done: impl Fn(bool) + 'static) {
    // WebKit shows plain text in a `<pre>`, also none. Site mods may add styles.
    const CODE: &str = "String(!document.body || (document.body.textContent.trim() === '' \
        && document.scripts.length === 0 && !document.body.querySelector(':not(pre, style)')))";
    run_in_frame(page, None, CODE, move |answer| {
        when_done(answer.as_deref() == Some("true"));
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(id: &str, frame: &str, count: usize) -> Option<AnswerOfFrame> {
        let found = TextMatch {
            range: TextRange {
                start: 0,
                end: 1,
                text: "a".into(),
                frame: frame.into(),
            },
            before: String::new(),
            after: String::new(),
        };
        Some(AnswerOfFrame::Found {
            id: id.into(),
            frame: frame.into(),
            count,
            matches: vec![found; count],
        })
    }

    #[test]
    fn the_matches_of_all_frames_are_added_up_in_order() {
        let (sender, receiver) = oneshot::channel();
        let search = SearchOfFrames {
            answers: vec![
                answer("page", "", 1),
                answer("late", "10", 2),
                None,
                answer("early", "9.1", 2),
                answer("late", "10", 2),
            ],
            unanswered: 0,
            limit: 4,
            sender,
        };
        assert_eq!(search.finish(), HashSet::from([2, 4]));
        let found = futures::executor::block_on(receiver).unwrap().unwrap();
        assert_eq!(found.count, 5);
        let frames = found.matches.iter().map(|found| &*found.range.frame);
        assert_eq!(frames.collect::<Vec<_>>(), ["", "9.1", "9.1", "10"]);
    }
}
