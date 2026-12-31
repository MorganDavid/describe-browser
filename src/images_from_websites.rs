//! The images from websites that mods show with `Image` of `core/ui`: which may be shown, when
//! each is downloaded, and keeping them in memory. Nothing that a website sent is written to a
//! file. The site icons box downloads and reads the files.
//!
//! Websites choose the files, and often the addresses too, so nothing about them is trusted. And
//! a mod must not learn anything about a download: whether it worked, how large the image is, or
//! when it came. So the space for an image never depends on it, and what is wrong is only told to
//! people and agents.

use crate::{
    drawing_pictures_sharply::{count_pixels, prepare_to_draw, resize},
    mod_finder::WebsitesToShowImagesFrom,
    reactivity::{Key, publish, read},
    site_icons::{CheckRedirect, PictureDownloader, read_pixels_of_picture_from_website},
};
use anyhow::{Result, bail, ensure};
use futures::future::{Either, select};
use gpui::{
    App, AppContext as _, AsyncApp, Context, Entity, Global, Pixels, RenderImage, Size, Task, px,
    size,
};
use std::{
    collections::{HashMap, VecDeque},
    pin::pin,
    rc::Rc,
    sync::Arc,
    time::{Duration, Instant},
};
use url::Url;

/// A mod could write a lot into an address, and so send it to the website.
const LONGEST_ADDRESS: usize = 2048;
/// Of one file.
const MOST_BYTES: usize = 4 * 1024 * 1024;
/// For the download and for reading the file.
const LONGEST_DOWNLOAD: Duration = Duration::from_secs(15);
/// Of all mods together. The others wait in line.
const MOST_DOWNLOADS_AT_ONCE: usize = 6;
/// How many downloads one mod may begin in [`TIME_OF_LIMIT`].
const MOST_DOWNLOADS_OF_ONE_MOD: usize = 60;
const TIME_OF_LIMIT: Duration = Duration::from_secs(60);
/// Only if the image is drawn again.
const TRY_AGAIN_AFTER: Duration = Duration::from_secs(60);
/// Of every image together: the files, and the pixels that were made of them.
const MOST_MEMORY: usize = 64 * 1024 * 1024;
const MOST_SIZES_OF_ONE_IMAGE: usize = 8;
/// A size that was drawn just now may still be on screen.
const KEEP_A_SIZE_FOR: Duration = Duration::from_secs(2);
const LARGEST_SIDE_DRAWN: f32 = 2048.;
/// Enough to know which image it is.
const MOST_TOLD_OF_ADDRESS: usize = 120;

pub struct ImagesFromWebsites {
    downloader: Rc<dyn PictureDownloader>,
    images: HashMap<ImageId, ImageOfMod>,
    /// Those that wait for their download. Some may be gone, or have been downloaded since.
    line: VecDeque<ImageId>,
    /// When each mod began its last downloads, the oldest first.
    began: HashMap<Rc<str>, VecDeque<Instant>>,
    /// Draws the images again that a mod had too many of.
    looks_again: HashMap<Rc<str>, Task<()>>,
}

/// Each mod has its own, because each may show images from other websites.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
struct ImageId {
    mod_id: Rc<str>,
    address: String,
}

struct ImageOfMod {
    /// What the mod was allowed when this began. With another list, a redirect could have ended
    /// in another way.
    websites: WebsitesToShowImagesFrom,
    /// The space in which it was drawn last, in pixels of the screen.
    space: Size<u32>,
    last_used: Instant,
    state: StateOfImage,
}

enum StateOfImage {
    InLine,
    Downloading(#[expect(dead_code, reason = "it stops when it is dropped")] Task<()>),
    Ready(ReadyImage),
    Failed { at: Instant, problem: String },
}

struct ReadyImage {
    file: Arc<[u8]>,
    /// Never empty.
    drawn: Vec<DrawnImage>,
    resizes: Option<Task<()>>,
}

struct DrawnImage {
    space: Size<u32>,
    picture: Arc<RenderImage>,
    last_used: Instant,
}

/// For [`look_up_image_from_website`], because what draws a mod knows no boxes.
struct SharedImagesFromWebsites(Entity<ImagesFromWebsites>);

impl Global for SharedImagesFromWebsites {}

/// Why there is no image, for whoever wrote the mod.
#[derive(Clone, Debug, PartialEq)]
pub enum WhyThereIsNoImage {
    /// This follows only from the address and the mod's `mod.json`, so the mod may find out.
    IsRefused(String),
    /// Never let the mod find out about this.
    Failed(String),
}

/// The image at this address, `None` while it is on its way, or why there is none. It fits in `space`, and may have another shape. `scale_factor` is that of the window.
///
/// Never waits. The first time that a mod draws an address, its download begins.
pub fn look_up_image_from_website(
    address: &str,
    mod_id: &Rc<str>,
    websites: &WebsitesToShowImagesFrom,
    space: Size<Pixels>,
    scale_factor: f32,
    cx: &mut App,
) -> Result<Option<Arc<RenderImage>>, WhyThereIsNoImage> {
    read(Key::ImagesFromWebsites);
    let id = ImageId {
        mod_id: mod_id.clone(),
        address: understand_address(address, websites).map_err(WhyThereIsNoImage::IsRefused)?,
    };
    let space = space.map(|side| {
        let side = (f32::from(side) * scale_factor).ceil();
        side.clamp(1., LARGEST_SIDE_DRAWN) as u32
    });
    let Some(SharedImagesFromWebsites(images)) = cx.try_global() else {
        let problem = "images from websites can't be shown yet";
        return Err(WhyThereIsNoImage::IsRefused(problem.into()));
    };
    images
        .clone()
        .update(cx, |images, cx| images.look_up(id, websites, space, cx))
        .map_err(WhyThereIsNoImage::Failed)
}

fn understand_address(
    address: &str,
    websites: &WebsitesToShowImagesFrom,
) -> Result<String, String> {
    check_length(address)?;
    let mut url = Url::parse(address)
        .map_err(|_| format!("{:?} isn't the address of an image", shorten(address)))?;
    websites.check_address(&url)?;
    url.set_fragment(None);
    // Some letters are longer once they are written as websites want them.
    check_length(url.as_str())?;
    Ok(url.into())
}

fn check_length(address: &str) -> Result<(), String> {
    if address.len() > LONGEST_ADDRESS {
        return Err(format!(
            "the address of an image is longer than {LONGEST_ADDRESS} letters: {}",
            shorten(address)
        ));
    }
    Ok(())
}

fn shorten(address: &str) -> String {
    match address.char_indices().nth(MOST_TOLD_OF_ADDRESS) {
        Some((end, _)) => format!("{}…", &address[..end]),
        None => address.into(),
    }
}

/// For what may end up in the log. What comes after the `?` is often a key to the image.
fn tell_address(address: &str) -> String {
    match address.split_once('?') {
        Some((before, _)) => format!("{}?…", shorten(before)),
        None => shorten(address),
    }
}

impl ImagesFromWebsites {
    pub fn start(downloader: Rc<dyn PictureDownloader>, cx: &mut App) -> Entity<Self> {
        let images = cx.new(|_| Self {
            downloader,
            images: HashMap::new(),
            line: VecDeque::new(),
            began: HashMap::new(),
            looks_again: HashMap::new(),
        });
        cx.set_global(SharedImagesFromWebsites(images.clone()));
        images
    }

    fn look_up(
        &mut self,
        id: ImageId,
        websites: &WebsitesToShowImagesFrom,
        space: Size<u32>,
        cx: &mut Context<Self>,
    ) -> Result<Option<Arc<RenderImage>>, String> {
        let now = cx.background_executor().now();
        let is_out_of_date = self.images.get(&id).is_some_and(|image| {
            let may_try_again = matches!(
                &image.state,
                StateOfImage::Failed { at, .. } if now - *at >= TRY_AGAIN_AFTER
            );
            may_try_again || image.websites != *websites
        });
        if is_out_of_date {
            self.forget(&id, cx);
        }
        if !self.images.contains_key(&id) {
            self.count_download(&id.mod_id, now, cx)?;
            let image = ImageOfMod {
                websites: websites.clone(),
                space,
                last_used: now,
                state: StateOfImage::InLine,
            };
            self.images.insert(id.clone(), image);
            self.line.push_back(id.clone());
            self.begin_downloads(cx);
        }
        let image = self.images.get_mut(&id).expect("it was just put there");
        image.space = space;
        image.last_used = now;
        match &mut image.state {
            StateOfImage::InLine | StateOfImage::Downloading(_) => Ok(None),
            StateOfImage::Failed { problem, .. } => Err(problem.clone()),
            StateOfImage::Ready(ready) => Ok(Some(ready.look_up(&id, space, now, cx))),
        }
    }

    /// Refuses the download if the mod began too many. Then it draws again once it may.
    fn count_download(
        &mut self,
        mod_id: &Rc<str>,
        now: Instant,
        cx: &mut Context<Self>,
    ) -> Result<(), String> {
        let began = self.began.entry(mod_id.clone()).or_default();
        while began
            .front()
            .is_some_and(|began| now - *began >= TIME_OF_LIMIT)
        {
            began.pop_front();
        }
        if began.len() < MOST_DOWNLOADS_OF_ONE_MOD {
            began.push_back(now);
            return Ok(());
        }
        let wait = TIME_OF_LIMIT - (now - began[0]);
        self.looks_again.entry(mod_id.clone()).or_insert_with(|| {
            let mod_id = mod_id.clone();
            cx.spawn(async move |this, cx| {
                cx.background_executor().timer(wait).await;
                let look_again = |this: &mut Self, cx: &mut Context<Self>| {
                    publish(Key::ImagesFromWebsites, cx);
                    this.looks_again.remove(&mod_id)
                };
                // Fails only if the browser quits. The task can't be dropped while it runs this.
                let this_task = this.update(cx, look_again).ok();
                drop(this_task);
            })
        });
        Err(format!(
            "this mod showed more than {MOST_DOWNLOADS_OF_ONE_MOD} new images from websites in \
             {} seconds, so the others wait. Show fewer at once, such as only those that can be \
             seen",
            TIME_OF_LIMIT.as_secs()
        ))
    }

    fn begin_downloads(&mut self, cx: &mut Context<Self>) {
        let images = self.images.values();
        let mut running = images
            .filter(|image| matches!(image.state, StateOfImage::Downloading(_)))
            .count();
        while running < MOST_DOWNLOADS_AT_ONCE
            && let Some(id) = self.line.pop_front()
        {
            let Some(image) = self.images.get_mut(&id) else {
                continue;
            };
            if !matches!(image.state, StateOfImage::InLine) {
                continue;
            }
            let downloader = self.downloader.clone();
            let (websites, space) = (image.websites.clone(), image.space);
            let address = id.address.clone();
            image.state = StateOfImage::Downloading(cx.spawn(async move |this, cx| {
                let image = download_image(downloader, address, websites, space, cx).await;
                let finish = |this: &mut Self, cx: &mut Context<Self>| {
                    this.finish_download(&id, space, image, cx)
                };
                // Fails only if the browser quits.
                let this_task = this.update(cx, finish).ok();
                drop(this_task);
            }));
            running += 1;
        }
    }

    /// Returns the state with the task of the download, because that can't be dropped while it
    /// runs this.
    fn finish_download(
        &mut self,
        id: &ImageId,
        space: Size<u32>,
        downloaded: Result<(Arc<[u8]>, Arc<RenderImage>)>,
        cx: &mut Context<Self>,
    ) -> Option<StateOfImage> {
        let now = cx.background_executor().now();
        let image = self.images.get_mut(id)?;
        let state = match downloaded {
            Ok((file, picture)) => StateOfImage::Ready(ReadyImage {
                file,
                drawn: vec![DrawnImage {
                    space,
                    picture,
                    last_used: now,
                }],
                resizes: None,
            }),
            Err(error) => StateOfImage::Failed {
                at: now,
                problem: explain_failure(id, &error),
            },
        };
        let before = std::mem::replace(&mut image.state, state);
        self.forget_what_is_too_much(id, now, cx);
        self.begin_downloads(cx);
        publish(Key::ImagesFromWebsites, cx);
        Some(before)
    }

    fn finish_resizing(
        &mut self,
        id: &ImageId,
        space: Size<u32>,
        resized: Result<Arc<RenderImage>>,
        cx: &mut Context<Self>,
    ) -> Option<Task<()>> {
        let now = cx.background_executor().now();
        let image = self.images.get_mut(id)?;
        let StateOfImage::Ready(ready) = &mut image.state else {
            return None;
        };
        let this_task = ready.resizes.take();
        match resized {
            Ok(picture) => {
                if ready.drawn.len() >= MOST_SIZES_OF_ONE_IMAGE {
                    forget_picture(ready.take_oldest_size(), cx);
                }
                ready.drawn.push(DrawnImage {
                    space,
                    picture,
                    last_used: now,
                });
            }
            // It worked before, so this is unlikely.
            Err(error) => {
                let problem = explain_failure(id, &error);
                let failed = StateOfImage::Failed { at: now, problem };
                forget_pictures_of(std::mem::replace(&mut image.state, failed), cx);
            }
        }
        self.forget_what_is_too_much(id, now, cx);
        publish(Key::ImagesFromWebsites, cx);
        this_task
    }

    fn forget(&mut self, id: &ImageId, cx: &mut App) {
        if let Some(image) = self.images.remove(id) {
            forget_pictures_of(image.state, cx);
        }
    }

    /// Keeps `newest`, and of the others those that were drawn last. The caller publishes.
    fn forget_what_is_too_much(&mut self, newest: &ImageId, now: Instant, cx: &mut App) {
        self.images.retain(|_, image| {
            !matches!(
                &image.state,
                StateOfImage::Failed { at, .. } if now - *at >= TRY_AGAIN_AFTER
            )
        });
        let count_bytes = |images: &HashMap<ImageId, ImageOfMod>| -> usize {
            images.values().map(ImageOfMod::count_bytes).sum()
        };
        while count_bytes(&self.images) > MOST_MEMORY {
            let ready = self.images.iter().filter(|(id, image)| {
                *id != newest && matches!(image.state, StateOfImage::Ready(_))
            });
            let oldest = ready.min_by_key(|(_, image)| image.last_used);
            if let Some(oldest) = oldest.map(|(id, _)| id.clone()) {
                self.set_aside_for_lack_of_memory(&oldest, now, cx);
                continue;
            }
            match self.images.get_mut(newest).map(|image| &mut image.state) {
                Some(StateOfImage::Ready(ready)) if ready.drawn.len() > 1 => {
                    forget_picture(ready.take_oldest_size(), cx);
                }
                _ => return,
            }
        }
    }
}

impl ImagesFromWebsites {
    /// It counts as failed, so it is downloaded again only when it is drawn after
    /// [`TRY_AGAIN_AFTER`]. If it were forgotten, one that is still on screen would be downloaded
    /// again at once, and take the place of another one on screen, without an end.
    fn set_aside_for_lack_of_memory(&mut self, id: &ImageId, now: Instant, cx: &mut App) {
        let Some(image) = self.images.get_mut(id) else {
            return;
        };
        let problem = format!(
            "the image {} was forgotten, because the images from websites together need more \
             than {} MB. It is downloaded again after {} seconds, if it is still shown. Show \
             fewer or smaller images at once",
            tell_address(&id.address),
            MOST_MEMORY / 1024 / 1024,
            TRY_AGAIN_AFTER.as_secs()
        );
        let failed = StateOfImage::Failed { at: now, problem };
        forget_pictures_of(std::mem::replace(&mut image.state, failed), cx);
    }
}

impl ImageOfMod {
    fn count_bytes(&self) -> usize {
        let StateOfImage::Ready(ready) = &self.state else {
            return 0;
        };
        let drawn = ready.drawn.iter();
        let pixels = drawn.filter_map(|drawn| Some(drawn.picture.as_bytes(0)?.len()));
        ready.file.len() + pixels.sum::<usize>()
    }
}

impl ReadyImage {
    /// Until it has the right size, this is another one, which GPUI makes larger or smaller.
    fn look_up(
        &mut self,
        id: &ImageId,
        space: Size<u32>,
        now: Instant,
        cx: &mut Context<ImagesFromWebsites>,
    ) -> Arc<RenderImage> {
        if let Some(drawn) = self.drawn.iter_mut().find(|drawn| drawn.space == space) {
            drawn.last_used = now;
            return drawn.picture.clone();
        }
        // Otherwise a mod with more sizes than that on screen would make them forever.
        let has_room = self.drawn.len() < MOST_SIZES_OF_ONE_IMAGE
            || self
                .drawn
                .iter()
                .any(|drawn| now - drawn.last_used >= KEEP_A_SIZE_FOR);
        if has_room && self.resizes.is_none() {
            let (id, file) = (id.clone(), self.file.clone());
            self.resizes = Some(cx.spawn(async move |this, cx| {
                let resize = async move { make_picture(file, space) };
                let resized = cx.background_executor().spawn(resize).await;
                let finish = |this: &mut ImagesFromWebsites, cx: &mut Context<_>| {
                    this.finish_resizing(&id, space, resized, cx)
                };
                // Fails only if the browser quits.
                let this_task = this.update(cx, finish).ok();
                drop(this_task);
            }));
        }
        let largest = self
            .drawn
            .iter_mut()
            .max_by_key(|drawn| u64::from(drawn.space.width) * u64::from(drawn.space.height))
            .expect("there is always one");
        largest.last_used = now;
        largest.picture.clone()
    }

    fn take_oldest_size(&mut self) -> Arc<RenderImage> {
        let places = 0..self.drawn.len();
        let oldest = places.min_by_key(|place| self.drawn[*place].last_used);
        self.drawn
            .remove(oldest.expect("there is always one"))
            .picture
    }
}

/// The address was chosen by a website, so this says no more of it than needed.
fn explain_failure(id: &ImageId, error: &anyhow::Error) -> String {
    let address = tell_address(&id.address);
    format!("the image {address} can't be shown: {error:#}")
}

fn forget_pictures_of(state: StateOfImage, cx: &mut App) {
    if let StateOfImage::Ready(ready) = state {
        for drawn in ready.drawn {
            forget_picture(drawn.picture, cx);
        }
    }
}

/// GPUI keeps every picture that was ever drawn, until it is told. That doesn't work for a window
/// that is being drawn, so it waits for the end of that.
fn forget_picture(picture: Arc<RenderImage>, cx: &mut App) {
    cx.defer(|cx| cx.drop_image(picture, None));
}

async fn download_image(
    downloader: Rc<dyn PictureDownloader>,
    address: String,
    websites: WebsitesToShowImagesFrom,
    space: Size<u32>,
    cx: &mut AsyncApp,
) -> Result<(Arc<[u8]>, Arc<RenderImage>)> {
    let executor = cx.background_executor().clone();
    let check_redirect: CheckRedirect = Arc::new(move |url| {
        check_length(url.as_str())
            .and_then(|()| websites.check_address(url))
            .map_err(|problem| format!("a redirect leads to another address, and {problem}"))
    });
    let work = async {
        let file = downloader
            .download(&address, MOST_BYTES, check_redirect)
            .await
            .map_err(anyhow::Error::msg)?;
        ensure!(file.len() <= MOST_BYTES, "the file is too large");
        let file: Arc<[u8]> = file.into();
        let kept = file.clone();
        let picture = executor.spawn(async move { make_picture(file, space) });
        Ok((kept, picture.await?))
    };
    let too_late = executor.timer(LONGEST_DOWNLOAD);
    match select(pin!(work), pin!(too_late)).await {
        Either::Left((image, _)) => image,
        Either::Right(_) => bail!("it took too long"),
    }
}

/// As large as it fits in `space`. Call this away from the UI thread.
fn make_picture(file: Arc<[u8]>, space: Size<u32>) -> Result<Arc<RenderImage>> {
    let picture = read_pixels_of_picture_from_website(file)?;
    let whole = size(px(picture.width() as f32), px(picture.height() as f32));
    let pixels = count_pixels(whole, space.map(|side| px(side as f32)), 1.);
    Ok(prepare_to_draw(resize(&picture, pixels)))
}

#[cfg(test)]
mod tests;
