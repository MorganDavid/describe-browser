//! The icons of websites: which page has which, downloading them, and keeping them. The only
//! box that knows icons. The web engine says which icons a page names, and `SiteIcon` in
//! `core/ui` asks what to draw. Asking never downloads anything. See
//! plans/17-site-icons-plan.md.
//!
//! Websites choose the addresses and the files, so nothing about them is trusted. Every picture
//! from a website is downloaded and read with the code in here, also those that mods show, which
//! the box in `images_from_websites.rs` asks for.

mod choose_icon;
mod download_icon;
mod read_picture;

pub use choose_icon::IconLink;
pub use download_icon::{CheckRedirect, DownloadWithoutCookies, PictureDownloader};
pub use read_picture::read_pixels_of_picture_from_website;

use crate::{
    reactivity::{Key, publish, read},
    storage::{SavedIcon, SavedPageWithIcon, Storage},
    tabs::TabId,
};
use anyhow::{Context as _, Result, ensure};
use choose_icon::{choose_icon, is_allowed_address};
use data_url::DataUrl;
use futures::{
    StreamExt,
    channel::mpsc::UnboundedReceiver,
    future::{Either, select},
};
use gpui::{App, AppContext, AsyncApp, Context, Entity, Global, RenderImage, Task, WeakEntity};
use read_picture::{make_small_png, prepare_to_draw};
use std::{
    collections::{HashMap, HashSet},
    pin::pin,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
use url::Url;
use uuid::Uuid;

const MOST_PAGES: usize = 1000;
const MOST_BYTES: usize = 1024 * 1024;
/// For the download and for reading the file.
const LONGEST_DOWNLOAD: Duration = Duration::from_secs(15);
const DOWNLOAD_AGAIN_AFTER: Duration = Duration::from_secs(7 * 24 * 60 * 60);
/// A page may name the same broken icon again and again.
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(60);
/// Some pages change their icon all the time.
const TIME_BETWEEN_CHANGES: Duration = Duration::from_secs(1);
const TIME_BEFORE_SAVING: Duration = Duration::from_secs(1);

/// What a page says about its icons. All addresses are those of the page.
#[derive(Clone, Debug, PartialEq)]
pub enum PageIconEvent {
    /// It starts to load, or was sent on to this address. Its icon links are on their way,
    /// unless it stops first.
    Loads {
        tab: TabId,
        url: String,
    },
    /// It has this address now, without loading anything. It says its icon links again.
    Moved {
        tab: TabId,
        url: String,
    },
    /// The HTML is there, or the links changed.
    NamesIcons {
        tab: TabId,
        url: String,
        /// Whether it was told to be dark. Some pages have another icon then.
        is_dark: bool,
        links: Vec<IconLink>,
    },
    /// It is complete, failed or was stopped.
    StoppedLoading(TabId),
    Closed(TabId),
}

/// What to draw for a page.
pub enum SiteIconNow {
    Known(Arc<RenderImage>),
    OnItsWay,
    /// There is nothing to wait for.
    Missing,
}

/// The address of a page, as a code. The addresses themselves would be a second list of
/// the pages you visited.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PageId(Uuid);

/// A page, in light or in dark mode, because some have another icon in each. Only this list
/// knows the mode. Two icons have two addresses, so the icons themselves don't need it.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct PageInMode(Uuid);

/// The address of an icon, as a code. It can be as long as the picture.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct IconId(Uuid);

impl PageId {
    fn of(url: &str) -> Self {
        // So that a missing slash at the end makes no difference.
        let complete = Url::parse(url).map_or_else(|_| url.to_string(), Into::into);
        Self(Uuid::new_v5(&Uuid::NAMESPACE_URL, complete.as_bytes()))
    }

    /// In light mode this is the same code, as in databases from before there were modes.
    fn in_mode(self, is_dark: bool) -> PageInMode {
        PageInMode(match is_dark {
            true => Uuid::new_v5(&self.0, b"dark"),
            false => self.0,
        })
    }
}

impl IconId {
    fn of(address: &str) -> Self {
        Self(Uuid::new_v5(&Uuid::NAMESPACE_URL, address.as_bytes()))
    }
}

struct Page {
    icon: IconId,
    /// In milliseconds since 1970.
    last_used_at: i64,
}

struct Icon {
    png: Vec<u8>,
    /// In milliseconds since 1970.
    downloaded_at: i64,
    /// Made when it is first drawn.
    drawn: Option<Arc<RenderImage>>,
    is_saved: bool,
}

#[derive(Default)]
struct PageInTab {
    page: Option<PageId>,
    /// Whether it will still say its icon links.
    is_loading: bool,
    last_change: Option<Instant>,
    /// A change that came too soon.
    next_change: Option<Task<()>>,
}

pub struct SiteIcons {
    downloader: Rc<dyn PictureDownloader>,
    storage: Storage,
    pages: HashMap<PageInMode, Page>,
    icons: HashMap<IconId, Icon>,
    tabs: HashMap<TabId, PageInTab>,
    /// The pages that get an icon once it is downloaded.
    waiting: HashMap<PageInMode, IconId>,
    downloads: HashMap<IconId, Task<()>>,
    /// When each last failed.
    failed: HashMap<IconId, Instant>,
    saves_soon: Option<Task<()>>,
    /// Whether there is something to save before quitting.
    has_changed: bool,
}

/// For [`look_up_icon`], because what draws a mod knows no boxes.
struct SharedSiteIcons(Entity<SiteIcons>);

impl Global for SharedSiteIcons {}

/// What to draw for the page with this address, on something dark or light. Never downloads
/// or waits.
pub fn look_up_icon(url: &str, is_dark: bool, cx: &mut App) -> SiteIconNow {
    read(Key::SiteIcons);
    let Some(SharedSiteIcons(icons)) = cx.try_global() else {
        return SiteIconNow::Missing;
    };
    icons
        .clone()
        .update(cx, |icons, _| icons.look_up(url, is_dark))
}

impl SiteIcons {
    /// Reads the saved icons before it returns, so that the first drawing has them.
    pub fn start(
        downloader: Rc<dyn PictureDownloader>,
        mut events: UnboundedReceiver<PageIconEvent>,
        storage: Storage,
        cx: &mut App,
    ) -> Entity<Self> {
        let this = cx.new(|cx| {
            cx.spawn(async move |this: WeakEntity<Self>, cx| {
                while let Some(event) = events.next().await {
                    if this.update(cx, |this, cx| this.hear(event, cx)).is_err() {
                        break;
                    }
                }
            })
            .detach();
            let (pages, icons) = load_saved(&storage);
            Self {
                downloader,
                storage,
                pages,
                icons,
                tabs: HashMap::new(),
                waiting: HashMap::new(),
                downloads: HashMap::new(),
                failed: HashMap::new(),
                saves_soon: None,
                has_changed: false,
            }
        });
        cx.set_global(SharedSiteIcons(this.clone()));
        this
    }

    fn look_up(&mut self, url: &str, is_dark: bool) -> SiteIconNow {
        let id = PageId::of(url);
        // Most pages have the same icon in both modes. So one that wasn't open in this mode
        // yet shows what it has.
        let modes = [is_dark, !is_dark].map(|is_dark| id.in_mode(is_dark));
        for page in modes {
            if let Some(page) = self.pages.get_mut(&page)
                && let Some(icon) = self.icons.get_mut(&page.icon)
            {
                page.last_used_at = now();
                self.has_changed = true;
                if icon.drawn.is_none() {
                    icon.drawn = prepare_to_draw(&icon.png).ok();
                }
                if let Some(picture) = &icon.drawn {
                    return SiteIconNow::Known(picture.clone());
                }
            }
        }
        let mut tabs = self.tabs.values();
        let is_on_its_way = modes.iter().any(|page| self.waiting.contains_key(page))
            || tabs.any(|tab| tab.is_loading && tab.page == Some(id));
        match is_on_its_way {
            true => SiteIconNow::OnItsWay,
            false => SiteIconNow::Missing,
        }
    }

    fn hear(&mut self, event: PageIconEvent, cx: &mut Context<Self>) {
        match event {
            PageIconEvent::Loads { tab, url } => {
                let page = PageInTab {
                    page: Some(PageId::of(&url)),
                    is_loading: true,
                    ..PageInTab::default()
                };
                self.tabs.insert(tab, page);
                publish(Key::SiteIcons, cx);
            }
            PageIconEvent::Moved { tab, url } => {
                let page = PageId::of(&url);
                let before = self.tabs.entry(tab).or_default().page.replace(page);
                if let Some(before) = before {
                    self.use_same_icon(before, page, cx);
                }
                publish(Key::SiteIcons, cx);
            }
            PageIconEvent::NamesIcons {
                tab,
                url,
                is_dark,
                links,
            } => {
                self.use_links_in_turn(tab, url, is_dark, links, cx);
            }
            PageIconEvent::StoppedLoading(tab) => {
                if let Some(tab) = self.tabs.get_mut(&tab)
                    && std::mem::take(&mut tab.is_loading)
                {
                    publish(Key::SiteIcons, cx);
                }
            }
            PageIconEvent::Closed(tab) => {
                if self.tabs.remove(&tab).is_some() {
                    publish(Key::SiteIcons, cx);
                }
            }
        }
    }

    /// Until the page says its links, so that the icon doesn't go away for a moment.
    fn use_same_icon(&mut self, from: PageId, to: PageId, cx: &mut Context<Self>) {
        for is_dark in [false, true] {
            let (from, to) = (from.in_mode(is_dark), to.in_mode(is_dark));
            if self.pages.contains_key(&to) {
                continue;
            }
            if let Some(icon) = self.pages.get(&from).map(|page| page.icon) {
                self.set_icon(to, icon, cx);
            } else if let Some(icon) = self.waiting.get(&from).copied() {
                self.waiting.insert(to, icon);
            }
        }
    }

    /// The first time at once, and later at most once a second for each tab.
    fn use_links_in_turn(
        &mut self,
        tab: TabId,
        url: String,
        is_dark: bool,
        links: Vec<IconLink>,
        cx: &mut Context<Self>,
    ) {
        let Some(known) = self.tabs.get_mut(&tab) else {
            return; // It closed.
        };
        let now = cx.background_executor().now();
        let since = known.last_change.map(|last| now - last);
        let wait = since.and_then(|since| TIME_BETWEEN_CHANGES.checked_sub(since));
        let Some(wait) = wait.filter(|wait| !wait.is_zero()) else {
            known.last_change = Some(now);
            known.next_change = None;
            // A page that is still there while the next one loads can speak too.
            if known.page == Some(PageId::of(&url)) {
                known.is_loading = false;
            }
            return self.use_links(&url, is_dark, &links, cx);
        };
        known.next_change = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(wait).await;
            let use_links = |this: &mut Self, cx: &mut Context<Self>| {
                // Taken out first, because this task is in there.
                let this_task = this.tabs.get_mut(&tab).and_then(|tab| {
                    tab.last_change = Some(cx.background_executor().now());
                    tab.next_change.take()
                });
                this.use_links(&url, is_dark, &links, cx);
                this_task
            };
            // Fails only if the window has closed.
            let this_task = this.update(cx, use_links).ok();
            drop(this_task);
        }));
    }

    fn use_links(&mut self, url: &str, is_dark: bool, links: &[IconLink], cx: &mut Context<Self>) {
        let page = PageId::of(url).in_mode(is_dark);
        self.waiting.remove(&page);
        if let Some(address) = choose_icon(url, links) {
            self.use_icon(page, address, cx);
        }
        publish(Key::SiteIcons, cx);
    }

    fn use_icon(&mut self, page: PageInMode, address: String, cx: &mut Context<Self>) {
        let id = IconId::of(&address);
        if let Some(icon) = self.icons.get(&id) {
            let age = now().saturating_sub(icon.downloaded_at);
            // A `data:` address is the picture, so that can't be old.
            let is_old = age > milliseconds(DOWNLOAD_AGAIN_AFTER) && !address.starts_with("data:");
            self.set_icon(page, id, cx);
            if !is_old {
                return;
            }
        }
        let now = cx.background_executor().now();
        self.failed.retain(|_, when| now - *when < TRY_AGAIN_AFTER);
        if self.failed.contains_key(&id) {
            return;
        }
        if !self.icons.contains_key(&id) {
            self.waiting.insert(page, id);
        }
        if !self.downloads.contains_key(&id) {
            let downloader = self.downloader.clone();
            let download = cx.spawn(async move |this, cx| {
                let png = download_icon(downloader, address, cx).await;
                let finish =
                    |this: &mut Self, cx: &mut Context<Self>| this.finish_download(id, png, cx);
                // Fails only if the window has closed.
                let this_task = this.update(cx, finish).ok();
                drop(this_task);
            });
            self.downloads.insert(id, download);
        }
    }

    /// Returns the task of the download, because that can't be dropped while it runs this.
    fn finish_download(
        &mut self,
        id: IconId,
        png: Result<Vec<u8>>,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let pages: Vec<_> = self.waiting.extract_if(|_, icon| *icon == id).collect();
        match png {
            Ok(png) => {
                let icon = Icon {
                    png,
                    downloaded_at: now(),
                    drawn: None,
                    is_saved: false,
                };
                let before = self.icons.insert(id, icon);
                forget_drawing(before, cx);
                for (page, _) in pages {
                    self.set_icon(page, id, cx);
                }
                self.save_soon(cx);
            }
            // Many websites have no icon, so this isn't a problem to show. An old one stays.
            Err(_) => {
                self.failed.insert(id, cx.background_executor().now());
            }
        }
        publish(Key::SiteIcons, cx);
        self.downloads.remove(&id)
    }

    fn set_icon(&mut self, page: PageInMode, icon: IconId, cx: &mut Context<Self>) {
        let now = Page {
            icon,
            last_used_at: now(),
        };
        let before = self.pages.insert(page, now);
        if before.is_none_or(|before| before.icon != icon) {
            self.save_soon(cx);
        }
    }

    fn save_soon(&mut self, cx: &mut Context<Self>) {
        self.has_changed = true;
        if self.saves_soon.is_some() {
            return;
        }
        self.saves_soon = Some(cx.spawn(async move |this, cx| {
            cx.background_executor().timer(TIME_BEFORE_SAVING).await;
            let save = |this: &mut Self, cx: &mut Context<Self>| {
                let this_task = this.saves_soon.take();
                this.save_now(cx);
                this_task
            };
            // Fails only if the window has closed.
            let this_task = this.update(cx, save).ok();
            drop(this_task);
        }));
    }

    /// Also remembers which icons were drawn lately. Nobody is left to hear whether it
    /// worked.
    pub fn save_before_quitting(&mut self, cx: &mut Context<Self>) {
        if self.has_changed {
            self.save_now(cx);
        }
    }

    fn save_now(&mut self, cx: &mut Context<Self>) {
        self.forget_unused(cx);
        self.has_changed = false;
        let pages = self.pages.iter().map(|(id, page)| SavedPageWithIcon {
            page: id.0,
            icon: page.icon.0,
            last_used_at: page.last_used_at,
        });
        let mut new_icons = Vec::new();
        for (id, icon) in &mut self.icons {
            if !std::mem::replace(&mut icon.is_saved, true) {
                new_icons.push(SavedIcon {
                    id: id.0,
                    png: icon.png.clone(),
                    downloaded_at: icon.downloaded_at,
                });
            }
        }
        let sent: Vec<_> = new_icons.iter().map(|icon| IconId(icon.id)).collect();
        let saved = self.storage.save_site_icons(pages.collect(), new_icons);
        cx.spawn(async move |this, cx| {
            // Without an answer, the browser is closing.
            let Ok(Err(error)) = saved.await else {
                return;
            };
            eprintln!("the icons of websites could not be saved: {error}");
            let try_again_later = |this: &mut Self, _: &mut Context<Self>| {
                this.has_changed = true;
                for id in sent {
                    if let Some(icon) = this.icons.get_mut(&id) {
                        icon.is_saved = false;
                    }
                }
            };
            this.update(cx, try_again_later).ok();
        })
        .detach();
    }

    /// Keeps the pages that were used last, and the icons that one of them uses.
    fn forget_unused(&mut self, cx: &mut Context<Self>) {
        if self.pages.len() > MOST_PAGES {
            let mut times: Vec<_> = self.pages.values().map(|page| page.last_used_at).collect();
            times.sort_unstable_by(|one, other| other.cmp(one));
            let oldest_kept = times[MOST_PAGES - 1];
            // Several may be just as old as the last one that fits.
            let mut room_for_oldest = times[..MOST_PAGES]
                .iter()
                .filter(|time| **time == oldest_kept)
                .count();
            self.pages.retain(|_, page| {
                if page.last_used_at == oldest_kept && room_for_oldest > 0 {
                    room_for_oldest -= 1;
                    return true;
                }
                page.last_used_at > oldest_kept
            });
        }
        let used: HashSet<_> = self.pages.values().map(|page| page.icon).collect();
        let unused = self.icons.extract_if(|id, _| !used.contains(id));
        for (_, icon) in unused.collect::<Vec<_>>() {
            forget_drawing(Some(icon), cx);
        }
    }
}

/// GPUI keeps every picture that was ever drawn, until it is told.
fn forget_drawing(icon: Option<Icon>, cx: &mut App) {
    if let Some(picture) = icon.and_then(|icon| icon.drawn) {
        cx.drop_image(picture, None);
    }
}

fn load_saved(storage: &Storage) -> (HashMap<PageInMode, Page>, HashMap<IconId, Icon>) {
    let (pages, icons) = storage.load_site_icons().unwrap_or_else(|error| {
        eprintln!("the icons of websites could not be read: {error}");
        Default::default()
    });
    let icons = icons.into_iter().map(|saved| {
        let icon = Icon {
            png: saved.png,
            downloaded_at: saved.downloaded_at,
            drawn: None,
            is_saved: true,
        };
        (IconId(saved.id), icon)
    });
    let pages = pages.into_iter().map(|saved| {
        let page = Page {
            icon: IconId(saved.icon),
            last_used_at: saved.last_used_at,
        };
        (PageInMode(saved.page), page)
    });
    (pages.collect(), icons.collect())
}

/// Returns a small PNG.
async fn download_icon(
    downloader: Rc<dyn PictureDownloader>,
    address: String,
    cx: &mut AsyncApp,
) -> Result<Vec<u8>> {
    let executor = cx.background_executor().clone();
    let work = async {
        let file = match address.starts_with("data:") {
            true => executor.spawn(async move { read_data(&address) }).await?,
            false => {
                let check_redirect: CheckRedirect = Arc::new(|url| match is_allowed_address(url) {
                    true => Ok(()),
                    false => Err("it was sent on to a place that isn't allowed".into()),
                });
                let file = downloader
                    .download(&address, MOST_BYTES, check_redirect)
                    .await;
                file.map_err(anyhow::Error::msg)?
            }
        };
        ensure!(file.len() <= MOST_BYTES, "the file is too large");
        executor.spawn(async move { make_small_png(file) }).await
    };
    let too_late = executor.timer(LONGEST_DOWNLOAD);
    match select(pin!(work), pin!(too_late)).await {
        Either::Left((png, _)) => png,
        Either::Right(_) => anyhow::bail!("it took too long"),
    }
}

/// The picture in a `data:` address.
fn read_data(address: &str) -> Result<Vec<u8>> {
    let data = DataUrl::process(address).ok().context("not an address")?;
    let decoded = data.decode_to_vec();
    let (file, _) = decoded.ok().context("it isn't written correctly")?;
    Ok(file)
}

/// In milliseconds since 1970.
fn now() -> i64 {
    milliseconds(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default(),
    )
}

fn milliseconds(time: Duration) -> i64 {
    i64::try_from(time.as_millis()).unwrap_or(i64::MAX)
}

#[cfg(test)]
mod tests;
