//! For tests: stands in for WebKit, which they can't use off the main thread.

use crate::{
    browser::{
        AnswerOfScript, ConsoleLine, FoundText, HeldLink, HighlightColor, LaterAnswerOfScript,
        LaterFoundText, LaterPictureOfPage, LaterResultOfTool, LaterToolsOfPage, LinkPress,
        OutcomeOfScript, PageEvent, PageState, PictureOfPage, SavedPageState, ShownPartOfPage,
        THE_TAB_IS_LOADING, THE_TAB_WAS_NEVER_SHOWN, THE_TAB_WENT_TO_ANOTHER_SITE, TextHighlight,
        TextMatch, TextRange, TextSearch, ToolOfPage, WebEngine, WebPage, WebsiteData,
    },
    downloads::{ComingFile, FileEvent, FileTransfer},
    page_questions::PageQuestion,
    site_icons::{CheckRedirect, IconLink, PageIconEvent, PictureDownloader},
    site_mods::{ReplyToSiteMod, SiteModEngine, SiteModEvent, SiteModNews, SiteModToRun},
    tabs::{Certificate, Live, TabId},
};
use anyhow::{Result, ensure};
use futures::{
    FutureExt,
    channel::{
        mpsc::{UnboundedReceiver, UnboundedSender, unbounded},
        oneshot,
    },
    future::LocalBoxFuture,
};
use gpui::VisualTestContext;
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    ffi::c_void,
    fs::File,
    os::unix::fs::FileExt as _,
    path::{Path, PathBuf},
    ptr::NonNull,
    rc::Rc,
};
use uuid::Uuid;

/// Loading this fails at once.
pub const REFUSED_ADDRESS: &str = "https://refused.example/";

#[derive(Clone)]
pub struct FakeWeb {
    events: UnboundedSender<PageEvent>,
    /// The open pages, in the order they were opened.
    pages: Rc<RefCell<Vec<FakeState>>>,
    /// Whether new pages load until their title is set. Otherwise they are done at
    /// once.
    pub pages_keep_loading: Rc<Cell<bool>>,
    /// Whether websites are told that you like them dark.
    pub is_dark: Rc<Cell<bool>>,
    pub site_mods: Rc<FakeSiteMods>,
    pub icons: Rc<FakeIcons>,
    pub files: Rc<FakeFiles>,
    pub website_data: Rc<FakeWebsiteData>,
    questions: Rc<RefCell<Option<UnboundedSender<PageQuestion>>>>,
}

type FileOrProblem = Result<Vec<u8>, String>;

/// What was asked to be cleared. It is done only when a test says so.
#[derive(Default)]
pub struct FakeWebsiteData {
    /// In the order they were asked for.
    cleared: RefCell<Vec<WebsiteData>>,
    unfinished: RefCell<Vec<Box<dyn FnOnce()>>>,
}

impl FakeWebsiteData {
    pub fn cleared(&self) -> Vec<WebsiteData> {
        self.cleared.borrow().clone()
    }

    /// Says that everything asked for so far is gone.
    pub fn finish(&self, cx: &mut VisualTestContext) {
        let unfinished = std::mem::take(&mut *self.unfinished.borrow_mut());
        for when_done in unfinished {
            when_done();
        }
        cx.run_until_parked();
    }
}

struct UnansweredDownload {
    address: String,
    check_redirect: CheckRedirect,
    answer: oneshot::Sender<FileOrProblem>,
}

/// What pages say about their icons, and the websites that those come from. Also the websites that
/// mods show images from.
#[derive(Default)]
pub struct FakeIcons {
    events: RefCell<Option<UnboundedSender<PageIconEvent>>>,
    /// The addresses, in the order they were asked for.
    asked: RefCell<Vec<String>>,
    unanswered: RefCell<Vec<UnansweredDownload>>,
}

/// The files that websites send.
#[derive(Default)]
pub struct FakeFiles {
    events: RefCell<Option<UnboundedSender<FileEvent>>>,
    transfers: RefCell<BTreeMap<Uuid, FakeTransfer>>,
}

#[derive(Clone, Default)]
pub struct FakeTransfer {
    /// `None` until the browser has said where it goes.
    pub saved_to: Option<PathBuf>,
    /// Like WebKit, it keeps the file open, so it doesn't notice a new name.
    file: Option<Rc<File>>,
    pub received_bytes: u64,
    pub is_stopped: bool,
}

struct FakeTransferOfFile {
    id: Uuid,
    files: Rc<FakeFiles>,
}

/// What the web engine was told about site mods.
#[derive(Default)]
pub struct FakeSiteMods {
    /// Those that run, by their IDs.
    pub running: RefCell<BTreeMap<String, SiteModToRun>>,
    /// Once set, the engine refuses every mod for this reason.
    pub refuses_because: RefCell<Option<String>>,
    /// Whether mods run, but never say that they are ready.
    pub are_never_ready: Cell<bool>,
    pub pages_may_load: Cell<bool>,
    pub sites_left_alone: RefCell<Vec<String>>,
    /// Whether macOS is too old for site mods.
    pub is_too_old: Cell<bool>,
    events: RefCell<Option<UnboundedSender<SiteModEvent>>>,
}

/// One page, with what it was asked to do.
struct FakeState {
    tab: TabId,
    url: String,
    title: String,
    is_loading: bool,
    can_go_back: bool,
    can_go_forward: bool,
    certificate: Option<Certificate>,
    zoom: f64,
    text: String,
    /// Whether it never answers a search, or whether it plays something.
    is_busy: bool,
    is_playing_video_or_audio: bool,
    is_using_camera_or_microphone: bool,
    /// Whether something draws it. Test windows never really do.
    is_on_screen: bool,
    /// In points.
    corner_radius: f64,
    /// What it was brought back from, if it was unloaded before.
    restored_from: Option<SavedPageState>,
    searches: Vec<TextSearch>,
    highlights: Vec<TextHighlight>,
    calls: Vec<String>,
    /// That the page offers to agents. Each answers with what it got.
    tools: Vec<ToolOfPage>,
    /// How every script of an agent ends.
    outcome_of_scripts: OutcomeOfScript,
    was_never_shown: bool,
    /// Where pages keep their console lines, from the next time one loads.
    keeps_console_lines_at: Vec<String>,
    /// `None` if this page loaded before it was told to keep them.
    console_lines: Option<Vec<ConsoleLine>>,
}

struct FakePage {
    tab: TabId,
    web: FakeWeb,
}

impl FakeWeb {
    pub fn new() -> (Self, UnboundedReceiver<PageEvent>) {
        let (events, receiver) = unbounded();
        let web = Self {
            events,
            pages: Rc::default(),
            pages_keep_loading: Rc::default(),
            is_dark: Rc::default(),
            site_mods: Rc::default(),
            icons: Rc::default(),
            files: Rc::default(),
            website_data: Rc::default(),
            questions: Rc::default(),
        };
        (web, receiver)
    }

    pub fn site_mod_engine(&self) -> (impl SiteModEngine + use<>, UnboundedReceiver<SiteModEvent>) {
        let (events, receiver) = unbounded();
        self.site_mods.events.replace(Some(events));
        (self.site_mods.clone(), receiver)
    }

    pub fn listen_to_questions(&self) -> UnboundedReceiver<PageQuestion> {
        let (questions, receiver) = unbounded();
        self.questions.replace(Some(questions));
        receiver
    }

    /// A page asks you something.
    pub fn ask(&self, question: PageQuestion, cx: &mut VisualTestContext) {
        let questions = self.questions.borrow();
        questions.as_ref().unwrap().unbounded_send(question).ok();
        cx.run_until_parked();
    }

    pub fn is_open(&self, tab: TabId) -> bool {
        self.pages.borrow().iter().any(|page| page.tab == tab)
    }

    /// In the order they were opened.
    pub fn open_tabs(&self) -> Vec<TabId> {
        self.pages.borrow().iter().map(|page| page.tab).collect()
    }

    pub fn page(&self, tab: TabId) -> Box<dyn WebPage> {
        self.pages.borrow_mut().push(FakeState {
            tab,
            url: "https://example.com/".into(),
            title: String::new(),
            is_loading: self.pages_keep_loading.get(),
            can_go_back: false,
            can_go_forward: false,
            certificate: None,
            zoom: 1.,
            text: String::new(),
            is_busy: false,
            is_playing_video_or_audio: false,
            is_using_camera_or_microphone: false,
            is_on_screen: false,
            corner_radius: 0.,
            restored_from: None,
            searches: Vec::new(),
            highlights: Vec::new(),
            calls: Vec::new(),
            tools: Vec::new(),
            outcome_of_scripts: OutcomeOfScript::Returned(serde_json::Value::Null),
            was_never_shown: false,
            keeps_console_lines_at: Vec::new(),
            console_lines: None,
        });
        Box::new(FakePage {
            tab,
            web: self.clone(),
        })
    }

    pub fn send(&self, event: PageEvent, cx: &mut VisualTestContext) {
        self.events.unbounded_send(event).unwrap();
        cx.run_until_parked();
    }

    pub fn set_title(&self, tab: TabId, title: &str, cx: &mut VisualTestContext) {
        self.with_page(tab, |page| {
            page.title = title.into();
            page.is_loading = false;
        });
        self.send(PageEvent::Changed(tab), cx);
    }

    /// Until it has a title.
    pub fn start_to_load(&self, tab: TabId, url: &str, cx: &mut VisualTestContext) {
        self.with_page(tab, |page| {
            page.url = url.into();
            page.is_loading = true;
        });
        self.send(PageEvent::Changed(tab), cx);
    }

    /// Another page has no tools, until it is given some.
    pub fn set_url(&self, tab: TabId, url: &str, cx: &mut VisualTestContext) {
        self.with_page(tab, |page| {
            page.url = url.into();
            page.tools.clear();
        });
        self.send(PageEvent::Changed(tab), cx);
    }

    /// Tools the page offers to agents, as if it registered them. Each answers with
    /// "`name` got `arguments`", and is noted in the page's calls.
    pub fn give_tools(&self, tab: TabId, names: &[&str]) {
        let tools = names.iter().map(|name| ToolOfPage {
            name: (*name).into(),
            title: None,
            description: format!("Does {name}."),
            input_schema: serde_json::json!({ "type": "object" }),
            annotations: None,
        });
        self.with_page(tab, |page| page.tools = tools.collect());
    }

    /// The fake runs no JavaScript: every script of an agent ends like this.
    pub fn end_scripts_of_agents_with(&self, tab: TabId, outcome: OutcomeOfScript) {
        self.with_page(tab, |page| page.outcome_of_scripts = outcome);
    }

    /// As a tab that was opened at the start and never shown, which has no size.
    pub fn pretend_it_was_never_shown(&self, tab: TabId) {
        self.with_page(tab, |page| page.was_never_shown = true);
    }

    /// Loads the page again, so that it keeps its console lines if it was told to.
    pub fn load_again(&self, tab: TabId) {
        self.with_page(tab, |page| {
            let keeps_them = page.keeps_console_lines_at.contains(&find_site(&page.url));
            page.console_lines = keeps_them.then(Vec::new);
        });
    }

    /// `console.log` in the page. Heard only if it keeps its lines.
    pub fn log_in_console(&self, tab: TabId, text: &str) {
        self.with_page(tab, |page| {
            if let Some(lines) = &mut page.console_lines {
                lines.push(ConsoleLine {
                    time: "2026-12-30T10:00:00.000Z".into(),
                    kind: "log".into(),
                    text: text.into(),
                });
            }
        });
    }

    pub fn sites_that_keep_console_lines(&self, tab: TabId) -> Vec<String> {
        self.with_page(tab, |page| page.keeps_console_lines_at.clone())
    }

    /// The page is at another address, and its website showed this certificate, or none.
    pub fn show_certificate(
        &self,
        tab: TabId,
        url: &str,
        certificate: Option<Certificate>,
        cx: &mut VisualTestContext,
    ) {
        self.with_page(tab, |page| {
            page.url = url.into();
            page.certificate = certificate;
        });
        self.send(PageEvent::Changed(tab), cx);
    }

    /// Whether the page has somewhere to go back and forward to.
    pub fn set_ways_to_go(
        &self,
        tab: TabId,
        (back, forward): (bool, bool),
        cx: &mut VisualTestContext,
    ) {
        self.with_page(tab, |page| {
            page.can_go_back = back;
            page.can_go_forward = forward;
        });
        self.send(PageEvent::Changed(tab), cx);
    }

    /// Clicks a link. The page's calls say whether it was followed or refused.
    pub fn press_link(&self, tab: TabId, press: LinkPress, cx: &mut VisualTestContext) {
        let link = Box::new(FakeLink {
            tab,
            web: self.clone(),
            url: press.url.clone(),
            is_followed: false,
        });
        self.send(PageEvent::LinkPressed { tab, press, link }, cx);
    }

    pub fn reach(&self, tab: TabId, url: &str, cx: &mut VisualTestContext) {
        let url = url.into();
        self.send(PageEvent::Reached { tab, url }, cx);
    }

    pub fn calls(&self, tab: TabId) -> Vec<String> {
        self.with_page(tab, |page| page.calls.clone())
    }

    pub fn set_text(&self, tab: TabId, text: &str) {
        self.with_page(tab, |page| page.text = text.into());
    }

    /// It never answers a search, or whether it plays something.
    pub fn make_busy(&self, tab: TabId) {
        self.with_page(tab, |page| page.is_busy = true);
    }

    /// How round its corners are, in points.
    pub fn corner_radius_of(&self, tab: TabId) -> f64 {
        self.with_page(tab, |page| page.corner_radius)
    }

    /// As if a mod drew the page somewhere, or stopped.
    pub fn set_on_screen(&self, tab: TabId, is_on_screen: bool) {
        self.with_page(tab, |page| page.is_on_screen = is_on_screen);
    }

    pub fn set_playing_video_or_audio(&self, tab: TabId, is_playing: bool) {
        self.with_page(tab, |page| page.is_playing_video_or_audio = is_playing);
    }

    pub fn set_using_camera_or_microphone(
        &self,
        tab: TabId,
        is_using: bool,
        cx: &mut VisualTestContext,
    ) {
        self.with_page(tab, |page| page.is_using_camera_or_microphone = is_using);
        self.send(PageEvent::Changed(tab), cx);
    }

    /// What the page was brought back from, if it was unloaded before.
    pub fn restored_from(&self, tab: TabId) -> Option<SavedPageState> {
        self.with_page(tab, |page| page.restored_from.clone())
    }

    /// What a page at this address saves when it is unloaded.
    pub fn saved_state_of(url: &str, zoom: f64) -> SavedPageState {
        SavedPageState {
            understood_only_by_the_engine: format!("state of {url}").into_bytes(),
            zoom,
        }
    }

    /// What was searched for since the last time.
    pub fn take_searches(&self, tab: TabId) -> Vec<TextSearch> {
        self.with_page(tab, |page| std::mem::take(&mut page.searches))
    }

    /// The highlights that are there, in the order they were set.
    pub fn highlights(&self, tab: TabId) -> Vec<TextHighlight> {
        self.with_page(tab, |page| page.highlights.clone())
    }

    fn with_page<Output>(&self, tab: TabId, act: impl FnOnce(&mut FakeState) -> Output) -> Output {
        let mut pages = self.pages.borrow_mut();
        act(pages.iter_mut().find(|page| page.tab == tab).unwrap())
    }
}

impl FakeIcons {
    pub fn listen(&self) -> UnboundedReceiver<PageIconEvent> {
        let (events, receiver) = unbounded();
        self.events.replace(Some(events));
        receiver
    }

    /// The page says that its icon is here, in light mode.
    pub fn name_icon(&self, tab: TabId, url: &str, icon: &str) {
        self.name_icon_in_mode(false, tab, url, icon);
    }

    pub fn name_icon_in_mode(&self, is_dark: bool, tab: TabId, url: &str, icon: &str) {
        self.tell(PageIconEvent::NamesIcons {
            tab,
            url: url.into(),
            is_dark,
            links: vec![IconLink {
                address: icon.into(),
                rel: "icon".into(),
                ..IconLink::default()
            }],
        });
    }

    pub fn tell(&self, event: PageIconEvent) {
        let events = self.events.borrow();
        events.as_ref().unwrap().unbounded_send(event).unwrap();
    }

    /// What was downloaded since the last time.
    pub fn take_asked(&self) -> Vec<String> {
        self.asked.take()
    }

    /// Returns whether someone still waited for it.
    pub fn answer(&self, icon: &str, answer: FileOrProblem) -> bool {
        let mut unanswered = self.unanswered.borrow_mut();
        let place = unanswered.iter().position(|it| it.address == icon);
        let download = unanswered.remove(place.expect("nobody asked for this icon"));
        download.answer.send(answer).is_ok()
    }

    /// The website sends this download on to another address, and that one answers, unless the
    /// browser doesn't want to go there.
    pub fn send_on(&self, address: &str, to: &str, answer: FileOrProblem) {
        let check = {
            let unanswered = self.unanswered.borrow();
            let download = unanswered.iter().find(|it| it.address == address);
            download.unwrap().check_redirect.clone()
        };
        let answer = check(&to.parse().unwrap()).and(answer);
        self.answer(address, answer);
    }

    /// How many still wait for an answer.
    pub fn count_unanswered(&self) -> usize {
        let unanswered = self.unanswered.borrow();
        unanswered
            .iter()
            .filter(|it| !it.answer.is_canceled())
            .count()
    }
}

impl FakeFiles {
    pub fn listen(&self) -> UnboundedReceiver<FileEvent> {
        let (events, receiver) = unbounded();
        self.events.replace(Some(events));
        receiver
    }

    /// A website sends a file.
    pub fn send(
        self: &Rc<Self>,
        tab: TabId,
        url: &str,
        name: &str,
        bytes: Option<u64>,
        cx: &mut VisualTestContext,
    ) -> Uuid {
        let id = Uuid::now_v7();
        let transfers = &self.transfers;
        transfers.borrow_mut().insert(id, FakeTransfer::default());
        let files = self.clone();
        let coming = ComingFile {
            id,
            tab,
            url: url.into(),
            suggested_name: name.into(),
            bytes,
            transfer: Box::new(FakeTransferOfFile { id, files }),
        };
        self.tell(FileEvent::Coming(coming), cx);
        id
    }

    pub fn receive(&self, id: Uuid, contents: &str) {
        let mut transfers = self.transfers.borrow_mut();
        let transfer = transfers.get_mut(&id).unwrap();
        transfer.received_bytes = contents.len() as u64;
        let file = transfer.file.as_ref().expect("it has no place yet");
        file.set_len(0).unwrap();
        file.write_all_at(contents.as_bytes(), 0).unwrap();
    }

    pub fn finish(&self, id: Uuid, contents: &str, cx: &mut VisualTestContext) {
        self.receive(id, contents);
        self.tell(FileEvent::Complete { id }, cx);
    }

    pub fn fail(&self, id: Uuid, problem: &str, cx: &mut VisualTestContext) {
        let problem = problem.into();
        self.tell(FileEvent::Broken { id, problem }, cx);
    }

    pub fn look_at(&self, id: Uuid) -> FakeTransfer {
        self.transfers.borrow()[&id].clone()
    }

    fn tell(&self, event: FileEvent, cx: &mut VisualTestContext) {
        let events = self.events.borrow();
        events.as_ref().unwrap().unbounded_send(event).ok();
        cx.run_until_parked();
    }
}

impl FileTransfer for FakeTransferOfFile {
    fn save_to(&self, file: &Path) {
        let mut transfers = self.files.transfers.borrow_mut();
        let transfer = transfers.get_mut(&self.id).unwrap();
        assert!(transfer.saved_to.is_none());
        transfer.file = Some(Rc::new(File::create_new(file).unwrap()));
        transfer.saved_to = Some(file.into());
    }

    fn received_bytes(&self) -> u64 {
        self.files.transfers.borrow()[&self.id].received_bytes
    }
}

impl Drop for FakeTransferOfFile {
    fn drop(&mut self) {
        let mut transfers = self.files.transfers.borrow_mut();
        transfers.get_mut(&self.id).unwrap().is_stopped = true;
    }
}

impl PictureDownloader for FakeIcons {
    fn download(
        &self,
        address: &str,
        _: usize,
        check_redirect: CheckRedirect,
    ) -> LocalBoxFuture<'static, FileOrProblem> {
        let (sender, answer) = oneshot::channel();
        self.asked.borrow_mut().push(address.into());
        self.unanswered.borrow_mut().push(UnansweredDownload {
            address: address.into(),
            check_redirect,
            answer: sender,
        });
        async move { answer.await.unwrap() }.boxed_local()
    }
}

/// A file with a picture of one colour.
pub fn make_icon_file(color: [u8; 3]) -> Vec<u8> {
    let picture = image::RgbImage::from_pixel(32, 32, image::Rgb(color));
    let mut file = std::io::Cursor::new(Vec::new());
    picture
        .write_to(&mut file, image::ImageFormat::Png)
        .unwrap();
    file.into_inner()
}

impl WebEngine for FakeWeb {
    fn open_page(
        &self,
        tab: TabId,
        url: &str,
        saved: Option<&SavedPageState>,
    ) -> Result<Box<dyn WebPage>> {
        let page = self.page(tab);
        let Some(saved) = saved else {
            page.load(url)?;
            return Ok(page);
        };
        let state = String::from_utf8_lossy(&saved.understood_only_by_the_engine);
        let restored_url = state.strip_prefix("state of ").unwrap_or(url).to_string();
        self.with_page(tab, |page| {
            page.url = restored_url.clone();
            page.zoom = saved.zoom;
            page.restored_from = Some(saved.clone());
            page.calls.push(format!("restore {restored_url}"));
        });
        Ok(page)
    }
    fn set_dark_mode(&self, is_dark: bool) {
        self.is_dark.set(is_dark);
    }
    fn clear_website_data(&self, kind: WebsiteData, when_done: Box<dyn FnOnce()>) {
        self.website_data.cleared.borrow_mut().push(kind);
        self.website_data.unfinished.borrow_mut().push(when_done);
    }
}

impl FakeSiteMods {
    pub fn tell(&self, version: Uuid, what: SiteModNews) {
        let events = self.events.borrow();
        let event = SiteModEvent { version, what };
        events.as_ref().unwrap().unbounded_send(event).unwrap();
    }

    /// As the background code of a mod that runs would, with `runtime.sendNativeMessage`. The
    /// answer is there once the browser has given it.
    pub fn send_message(&self, mod_id: &str, message: &str) -> AnswerToSiteMod {
        let version = self.running.borrow()[mod_id].version;
        let answer = AnswerToSiteMod::default();
        let heard = answer.clone();
        let reply = ReplyToSiteMod::new(move |answer| *heard.0.borrow_mut() = Some(answer));
        let message = message.into();
        self.tell(version, SiteModNews::SentMessage { message, reply });
        answer
    }
}

/// What a site mod heard back: JSON, or an error. `None` until then.
#[derive(Clone, Default)]
pub struct AnswerToSiteMod(Rc<RefCell<Option<Result<String, String>>>>);

impl AnswerToSiteMod {
    pub fn take(&self) -> Option<Result<String, String>> {
        self.0.borrow_mut().take()
    }
}

impl SiteModEngine for Rc<FakeSiteMods> {
    fn can_run_site_mods(&self) -> bool {
        !self.is_too_old.get()
    }

    fn run_site_mod(&self, site_mod: SiteModToRun) {
        assert!(site_mod.folder.join("manifest.json").is_file());
        let version = site_mod.version;
        if let Some(problem) = self.refuses_because.borrow().clone() {
            return self.tell(version, SiteModNews::Refused { problem });
        }
        let mod_id = site_mod.mod_id.clone();
        self.running.borrow_mut().insert(mod_id, site_mod);
        self.tell(version, SiteModNews::Runs);
        if !self.are_never_ready.get() {
            self.tell(version, SiteModNews::IsReady);
        }
    }

    fn stop_site_mod(&self, mod_id: &str) {
        self.running.borrow_mut().remove(mod_id);
    }

    fn let_pages_load(&self) {
        self.pages_may_load.set(true);
    }

    fn leave_sites_alone(&self, sites: &[String]) {
        self.sites_left_alone.replace(sites.to_vec());
    }
}

impl FakePage {
    fn call(&self, call: String) {
        self.web.with_page(self.tab, |page| page.calls.push(call));
    }
}

impl WebPage for FakePage {
    fn native_view(&self) -> NonNull<c_void> {
        // Test windows never read the pointer.
        NonNull::dangling()
    }
    fn state(&self) -> PageState {
        PageState {
            url: Some(self.web.with_page(self.tab, |page| page.url.clone())),
            title: self.web.with_page(self.tab, |page| page.title.clone()),
            live: match self.web.with_page(self.tab, |page| page.is_loading) {
                true => Live::Loading,
                false => Live::Ready,
            },
            can_go_back: self.web.with_page(self.tab, |page| page.can_go_back),
            can_go_forward: self.web.with_page(self.tab, |page| page.can_go_forward),
            certificate: self
                .web
                .with_page(self.tab, |page| page.certificate.clone()),
            is_using_camera_or_microphone: self
                .web
                .with_page(self.tab, |page| page.is_using_camera_or_microphone),
        }
    }
    fn load(&self, url: &str) -> Result<()> {
        ensure!(url != REFUSED_ADDRESS, "refused");
        self.call(format!("load {url}"));
        Ok(())
    }
    fn back(&self) {
        self.call("back".into());
    }
    fn forward(&self) {
        self.call("forward".into());
    }
    fn reload(&self) {
        self.call("reload".into());
    }
    fn open_native_password_manager(&self) {
        self.call("open native password manager".into());
    }
    fn zoom(&self) -> f64 {
        self.web.with_page(self.tab, |page| page.zoom)
    }
    fn set_zoom(&self, zoom: f64) {
        self.web.with_page(self.tab, |page| page.zoom = zoom);
        self.call(format!("zoom {zoom}"));
    }
    /// Knows only plain text. The real one is tested in tests/site_mods_in_webkit.rs.
    fn find_text(&self, search: &TextSearch) -> LaterFoundText {
        let (sender, receiver) = oneshot::channel();
        self.web.with_page(self.tab, |page| {
            page.searches.push(search.clone());
            let found = match search.is_pattern && search.text == "(" {
                true => Err("missing )".into()),
                false => Ok(find_in(&page.text, search)),
            };
            match page.is_busy {
                true => std::mem::forget(sender),
                false => drop(sender.send(found)),
            }
        });
        receiver
    }
    fn highlight_text(&self, highlight: &TextHighlight) {
        self.web.with_page(self.tab, |page| {
            let is_replaced = |known: &TextHighlight| {
                (&known.owner, &known.name) == (&highlight.owner, &highlight.name)
            };
            page.highlights.retain(|known| !is_replaced(known));
            if !highlight.ranges.is_empty() {
                page.highlights.push(highlight.clone());
            }
        });
    }
    fn remove_highlights_of(&self, owner: &str) {
        self.web.with_page(self.tab, |page| {
            page.highlights.retain(|known| known.owner != owner);
        });
    }
    fn recolor_highlights(&self, colors: &[HighlightColor]) {
        self.web.with_page(self.tab, |page| {
            for highlight in &mut page.highlights {
                let mut colors = colors.iter();
                let color = colors.find(|color| color.name == highlight.color.name);
                highlight.color = color.unwrap().clone();
            }
        });
    }
    fn scroll_to_text(&self, range: &TextRange) {
        self.call(format!("scroll to {} at {}", range.text, range.start));
    }
    fn save_state(&self) -> SavedPageState {
        let (url, zoom) = self
            .web
            .with_page(self.tab, |page| (page.url.clone(), page.zoom));
        FakeWeb::saved_state_of(&url, zoom)
    }
    fn is_on_screen(&self) -> bool {
        self.web.with_page(self.tab, |page| page.is_on_screen)
    }
    fn set_corner_radius(&self, radius: f64) {
        self.web
            .with_page(self.tab, |page| page.corner_radius = radius);
    }

    fn ask_whether_video_or_audio_plays(&self) -> oneshot::Receiver<bool> {
        let (sender, receiver) = oneshot::channel();
        self.web.with_page(self.tab, |page| match page.is_busy {
            true => std::mem::forget(sender),
            false => drop(sender.send(page.is_playing_video_or_audio)),
        });
        receiver
    }
    fn ask_for_tools_of_page(&self, checked_address: &str) -> LaterToolsOfPage {
        let (sender, receiver) = oneshot::channel();
        self.web.with_page(self.tab, |page| {
            let answer = match page.url == checked_address {
                true => Ok(page.tools.clone()),
                false => Err("the tab is going to another address".into()),
            };
            match page.is_busy {
                true => std::mem::forget(sender),
                false => drop(sender.send(answer)),
            }
        });
        receiver
    }
    fn call_tool_of_page(
        &self,
        checked_address: &str,
        tool: &str,
        arguments_as_json: &str,
    ) -> LaterResultOfTool {
        let (sender, receiver) = oneshot::channel();
        self.web.with_page(self.tab, |page| {
            page.calls
                .push(format!("call {tool} at {checked_address} with {arguments_as_json}"));
            let answer = if page.url != checked_address {
                Err("the tab went to another address before the tool was called".into())
            } else if !page.tools.iter().any(|known| known.name == tool) {
                Err(format!("The page has no tool named {tool}."))
            } else {
                Ok(format!("{tool} got {arguments_as_json}"))
            };
            match page.is_busy {
                true => std::mem::forget(sender),
                false => drop(sender.send(answer)),
            }
        });
        receiver
    }
    fn run_script_at_site(&self, site: &str, script: &str) -> LaterAnswerOfScript {
        let (sender, receiver) = oneshot::channel();
        self.web.with_page(self.tab, |page| {
            if find_site(&page.url) != site {
                sender.send(Err(THE_TAB_WENT_TO_ANOTHER_SITE.into())).ok();
                return;
            }
            page.calls.push(format!("run at {site}: {script}"));
            match page.is_busy {
                true => std::mem::forget(sender),
                false => drop(sender.send(Ok(AnswerOfScript {
                    outcome: page.outcome_of_scripts.clone(),
                    address: page.url.clone(),
                    console_lines_and_errors: page.console_lines.as_mut().map(std::mem::take),
                }))),
            }
        });
        receiver
    }
    fn take_picture_at_site(&self, site: &str) -> LaterPictureOfPage {
        let (sender, receiver) = oneshot::channel();
        self.web.with_page(self.tab, |page| {
            let picture = if page.is_loading {
                Err(THE_TAB_IS_LOADING.into())
            } else if page.was_never_shown {
                Err(THE_TAB_WAS_NEVER_SHOWN.into())
            } else if find_site(&page.url) != site {
                Err(THE_TAB_WENT_TO_ANOTHER_SITE.into())
            } else {
                page.calls.push(format!("picture at {site}"));
                Ok(PictureOfPage {
                    png: make_icon_file([0, 200, 0]),
                    width: 32,
                    height: 32,
                    shown_part: ShownPartOfPage {
                        scrolled_to_x: 0.,
                        scrolled_to_y: 640.,
                        width: 1000.,
                        height: 800.,
                        width_of_page: 1000.,
                        height_of_page: 3000.,
                    },
                })
            };
            sender.send(picture).ok();
        });
        receiver
    }
    fn keep_console_lines_at_sites(&self, sites: &[String]) {
        self.web.with_page(self.tab, |page| page.keeps_console_lines_at = sites.to_vec());
    }
}

/// Such as `https://example.com`.
fn find_site(address: &str) -> String {
    url::Url::parse(address).map(|url| url.origin().ascii_serialization()).unwrap_or_default()
}

fn find_in(text: &str, search: &TextSearch) -> FoundText {
    let (searched, wanted) = match search.match_case {
        true => (text.to_string(), search.text.clone()),
        false => (text.to_lowercase(), search.text.to_lowercase()),
    };
    let found = searched.match_indices(&wanted).map(|(start, _)| {
        let end = start + wanted.len();
        TextMatch {
            range: TextRange {
                start,
                end,
                text: text[start..end].into(),
                frame: String::new(),
            },
            before: text[..start].into(),
            after: text[end..].into(),
        }
    });
    let mut matches: Vec<_> = found.collect();
    let count = matches.len();
    matches.truncate(search.limit);
    FoundText { count, matches }
}

struct FakeLink {
    tab: TabId,
    web: FakeWeb,
    url: String,
    is_followed: bool,
}

impl HeldLink for FakeLink {
    fn follow(mut self: Box<Self>) {
        self.is_followed = true;
    }
}

impl Drop for FakeLink {
    fn drop(&mut self) {
        let what = if self.is_followed { "follow" } else { "refuse" };
        let mut pages = self.web.pages.borrow_mut();
        // It may have closed.
        if let Some(page) = pages.iter_mut().find(|page| page.tab == self.tab) {
            page.calls.push(format!("{what} {}", self.url));
        }
    }
}

impl Drop for FakePage {
    fn drop(&mut self) {
        let mut pages = self.web.pages.borrow_mut();
        pages.retain(|page| page.tab != self.tab);
    }
}
